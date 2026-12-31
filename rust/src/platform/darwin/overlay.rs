//! The pill on screen: a panel that never takes the focus and lets every
//! click through, painting whatever frame the shared pill logic hands it.
//! `pill.rs` beside this says where everything goes; this file draws it.

use super::pill::{
    label_room, layout, origin, Bars, Colour, Theme, WorkArea, BARS, BAR_FLOOR, BAR_GAP, BAR_RADIUS,
    BAR_SPAN, BAR_WIDTH, DARK, FONT_POINTS, FRAME_MS, GLYPH, HEIGHT, LIGHT,
};
use super::shell::{describe_window, on_main, save_drawing};
use crate::audio::Level;
use crate::pill::{self, Frame, Glyph, LabelStyle, Meter, State};
use crate::platform::{Pill, PillState};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBezierPath, NSColor, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSLineCapStyle, NSPanel, NSScreen, NSStatusWindowLevel, NSStringDrawing,
    NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What the view paints: a frame, its meter at this moment, and its label
/// already cut to fit.
struct Painted {
    frame: Frame,
    bars: Bars,
    label: String,
    label_size: (f64, f64),
    light: bool,
}

struct Overlay {
    panel: Retained<NSPanel>,
    view: Retained<PillView>,
    placed: Option<WorkArea>,
    last_tick: Instant,
}

struct Settings {
    level: Option<Level>,
    anchor: Option<(f64, f64)>,
    theme: String,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Settings> = const {
        RefCell::new(Settings { level: None, anchor: None, theme: String::new() })
    };
}

/// Whether the meter's clock is running. It runs only while a frame with a
/// meter is up, so a hidden pill costs nothing.
static TICKING: AtomicBool = AtomicBool::new(false);

fn fill(colour: Colour) {
    let [red, green, blue, alpha] = colour.channels();
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha).setFill();
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn rounded(area: NSRect, radius: f64, colour: Colour) {
    fill(colour);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, radius, radius).fill();
}

fn label_attributes(bold: bool, colour: Colour) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
    let font = if bold {
        NSFont::boldSystemFontOfSize(FONT_POINTS)
    } else {
        NSFont::systemFontOfSize(FONT_POINTS)
    };
    let [red, green, blue, alpha] = colour.channels();
    let ink = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha);
    let keys: [&NSAttributedStringKey; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [&font, &ink];
    NSDictionary::from_slices(&keys, &values)
}

fn label_colour(style: LabelStyle, theme: &Theme) -> Colour {
    match style {
        LabelStyle::Plain => theme.text,
        LabelStyle::Muted => theme.dim,
        LabelStyle::Danger => theme.danger,
    }
}

fn measured(text: &str, bold: bool) -> (f64, f64) {
    let size =
        unsafe { NSString::from_str(text).sizeWithAttributes(Some(&label_attributes(bold, DARK.text))) };
    (size.width.ceil(), size.height.ceil())
}

/// A label cut short with an ellipsis until it fits its room.
fn fitted(frame: &Frame) -> (String, (f64, f64)) {
    if frame.label.is_empty() {
        return (String::new(), (0.0, 0.0));
    }
    let bold = frame.label_style != LabelStyle::Muted;
    let room = label_room(frame);
    let mut text = frame.label.clone();
    let mut kept: Vec<char> = frame.label.chars().collect();
    loop {
        let size = measured(&text, bold);
        if size.0 <= room || kept.len() <= 1 {
            return (text, (size.0.min(room), size.1));
        }
        kept.pop();
        text = format!("{}…", kept.iter().collect::<String>().trim_end());
    }
}

/// The mode's glyph on a 24-unit grid: a microphone in its cradle, with
/// three lines beside it for cleanup; or a warning triangle.
fn glyph(kind: Glyph, x: f64, y: f64, unit: f64, theme: &Theme) {
    let at = |left: f64, top: f64, w: f64, h: f64| rect(x + left * unit, y + top * unit, w * unit, h * unit);
    if kind == Glyph::Warning {
        fill(theme.danger);
        let triangle = NSBezierPath::bezierPath();
        triangle.moveToPoint(NSPoint::new(x + 12.0 * unit, y + 2.4 * unit));
        triangle.lineToPoint(NSPoint::new(x + 23.0 * unit, y + 21.4 * unit));
        triangle.lineToPoint(NSPoint::new(x + 1.0 * unit, y + 21.4 * unit));
        triangle.closePath();
        triangle.fill();
        let hole = Colour(theme.surface.0, 1.0);
        rounded(at(10.9, 8.5, 2.2, 7.0), unit, hole);
        rounded(at(10.7, 17.0, 2.6, 2.6), 1.3 * unit, hole);
        return;
    }
    let ink = theme.text;
    rounded(at(9.48, 4.02, 5.04, 8.82), 2.52 * unit, ink);
    let [red, green, blue, alpha] = ink.channels();
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha).setStroke();
    let cradle = NSBezierPath::bezierPath();
    cradle.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
        NSPoint::new(x + 12.0 * unit, y + 10.74 * unit),
        5.46 * unit,
        0.0,
        180.0,
    );
    cradle.setLineWidth(1.68 * unit);
    cradle.setLineCapStyle(NSLineCapStyle::Round);
    cradle.stroke();
    rounded(at(11.16, 15.78, 1.68, 2.94), 0.0, ink);
    rounded(at(8.22, 18.38, 7.56, 1.85), 0.92 * unit, ink);
    if kind == Glyph::Cleanup {
        for (width, line_y) in [(4.8, 7.5), (3.6, 12.0), (2.4, 16.5)] {
            rounded(at(18.6, line_y, width, 2.0), unit, ink);
        }
    }
}

fn paint(painted: &Painted, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    let theme = if painted.light { &LIGHT } else { &DARK };
    let frame = &painted.frame;
    let plan = layout(frame, painted.label_size.0);
    rounded(bounds, h / 2.0, theme.surface);
    rounded(bounds, h / 2.0, theme.border);
    rounded(
        rect(1.0, 1.0, w - 2.0, h - 2.0),
        h / 2.0 - 1.0,
        Colour(theme.surface.0, 1.0),
    );
    if let (Some(kind), Some(x)) = (frame.glyph, plan.glyph_x) {
        glyph(kind, x, (h - GLYPH) / 2.0, GLYPH / 24.0, theme);
    }
    if let Some(x) = plan.meter_x {
        for (index, value) in painted.bars.heights.iter().enumerate() {
            let height = (*value as f64 * BAR_SPAN).max(BAR_FLOOR);
            let colour = if painted.bars.silent() {
                theme.silent
            } else {
                theme.meter.0.mix(theme.meter.1, index as f64 / (BARS - 1) as f64)
            };
            rounded(
                rect(
                    x + index as f64 * (BAR_WIDTH + BAR_GAP),
                    (h - height) / 2.0,
                    BAR_WIDTH,
                    height,
                ),
                BAR_RADIUS,
                colour,
            );
        }
    }
    if let (false, Some(x)) = (painted.label.is_empty(), plan.label_x) {
        let attributes = label_attributes(
            frame.label_style != LabelStyle::Muted,
            label_colour(frame.label_style, theme),
        );
        let top = ((h - painted.label_size.1) / 2.0).round();
        unsafe {
            NSString::from_str(&painted.label)
                .drawAtPoint_withAttributes(NSPoint::new(x, top), Some(&attributes))
        };
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CadentPillView"]
    #[ivars = RefCell<Painted>]
    struct PillView;

    impl PillView {
        /// The pill is laid out from its top-left corner, as its
        /// measurements are written.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            paint(&self.ivars().borrow(), self.bounds());
        }
    }
);

fn make(mtm: MainThreadMarker) -> Overlay {
    let frame = rect(0.0, 0.0, super::pill::MIN_WIDTH, HEIGHT);
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        frame,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setLevel(NSStatusWindowLevel);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    let view = PillView::alloc(mtm).set_ivars(RefCell::new(Painted {
        frame: Frame::hidden(),
        bars: Bars::default(),
        label: String::new(),
        label_size: (0.0, 0.0),
        light: false,
    }));
    let view: Retained<PillView> = unsafe { msg_send![super(view), initWithFrame: frame] };
    panel.setContentView(Some(&view));
    Overlay {
        panel,
        view,
        placed: None,
        last_tick: Instant::now(),
    }
}

/// Whether macOS is showing its dark appearance.
fn system_is_dark(mtm: MainThreadMarker) -> bool {
    NSApplication::sharedApplication(mtm)
        .effectiveAppearance()
        .name()
        .to_string()
        .contains("Dark")
}

/// The display the pill comes up on: the one with the keyboard focus.
fn work_area(mtm: MainThreadMarker) -> Option<WorkArea> {
    let area = NSScreen::mainScreen(mtm)?.visibleFrame();
    Some(WorkArea {
        x: area.origin.x,
        y: area.origin.y,
        width: area.size.width,
        height: area.size.height,
    })
}

/// One frame of the meter, thirty times a second while one is showing.
fn tick(_mtm: MainThreadMarker) {
    OVERLAY.with_borrow_mut(|overlay| {
        let Some(overlay) = overlay else { return };
        let mut painted = overlay.view.ivars().borrow_mut();
        let Some(mode) = painted.frame.meter else {
            TICKING.store(false, Ordering::SeqCst);
            return;
        };
        let now = Instant::now();
        let elapsed = now.duration_since(overlay.last_tick).as_secs_f32() * 1000.0;
        overlay.last_tick = now;
        let heard = SETTINGS.with_borrow(|s| s.level.as_ref().map(Level::get).unwrap_or(0.0));
        painted.bars.advance(mode, heard, elapsed.max(1.0));
        drop(painted);
        overlay.view.setNeedsDisplay(true);
    });
}

fn start_ticking() {
    if TICKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("cadent-pill-clock".into())
        .spawn(|| {
            while TICKING.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(FRAME_MS));
                on_main(tick);
            }
        });
}

/// Show a frame, or hide the pill. The display is chosen when the pill
/// comes up and kept until it goes, so it does not jump mid-dictation.
pub(crate) fn show(mtm: MainThreadMarker, frame: Frame) {
    OVERLAY.with_borrow_mut(|slot| {
        if frame.state == State::Hidden {
            TICKING.store(false, Ordering::SeqCst);
            if let Some(overlay) = slot {
                overlay.view.ivars().borrow_mut().frame = frame;
                overlay.placed = None;
                overlay.panel.orderOut(None);
            }
            return;
        }
        let overlay = slot.get_or_insert_with(|| make(mtm));
        let (anchor, light) = SETTINGS.with_borrow(|s| {
            (
                s.anchor,
                s.theme == "light" || (s.theme != "dark" && !system_is_dark(mtm)),
            )
        });
        let coming_up = overlay.placed.is_none();
        let work = overlay.placed.or_else(|| work_area(mtm));
        overlay.placed = work;
        let (label, label_size) = fitted(&frame);
        let width = layout(&frame, label_size.0).width;
        {
            let mut painted = overlay.view.ivars().borrow_mut();
            if coming_up || (frame.meter == Some(Meter::Voice) && painted.frame.state != State::Recording) {
                painted.bars = Bars::default();
            }
            painted.label = label;
            painted.label_size = label_size;
            painted.light = light;
            painted.frame = frame.clone();
        }
        if let Some(work) = work {
            let (x, y) = origin(work, anchor, width);
            overlay.panel.setFrame_display(rect(x, y, width, HEIGHT), true);
        }
        overlay.last_tick = Instant::now();
        overlay.view.setNeedsDisplay(true);
        overlay.panel.orderFrontRegardless();
        if frame.meter.is_some() {
            start_ticking();
        } else {
            TICKING.store(false, Ordering::SeqCst);
        }
    });
}

pub struct DarwinPill;

impl Pill for DarwinPill {
    fn show(&self, state: PillState) {
        let state = match state {
            PillState::Hidden => State::Hidden,
            PillState::Recording => State::Recording,
            PillState::Working => State::Transcribing,
        };
        self.show_frame(&pill::frame(state, false, ""));
    }

    fn show_frame(&self, frame: &Frame) {
        let frame = frame.clone();
        on_main(move |mtm| show(mtm, frame));
    }

    fn set_level(&self, level: Level) {
        on_main(move |_| SETTINGS.with_borrow_mut(|s| s.level = Some(level)));
    }

    fn place(&self, anchor: Option<(f64, f64)>) {
        on_main(move |_| SETTINGS.with_borrow_mut(|s| s.anchor = anchor));
    }

    fn set_theme(&self, theme: &str) {
        let theme = theme.to_string();
        on_main(move |_| SETTINGS.with_borrow_mut(|s| s.theme = theme));
    }
}

/// The pill, for the test driver: what it shows, where it is, whether it is
/// on screen, and that it can neither take the focus nor a click.
pub(crate) fn describe(_mtm: MainThreadMarker, pictures: Option<&Path>, name: &str) -> String {
    OVERLAY.with_borrow(|overlay| match overlay {
        None => "pill: never shown".to_string(),
        Some(overlay) => {
            let painted = overlay.view.ivars().borrow();
            if let (Some(dir), true) = (pictures, painted.frame.visible()) {
                save_drawing(&overlay.view, &dir.join(format!("pill-{name}.png")));
            }
            let panel = &overlay.panel;
            format!(
                "pill: {name} state={:?} label={:?} light={} {} can_become_key={} is_key={} ignores_mouse={} opaque={} nonactivating={}",
                painted.frame.state,
                painted.label,
                painted.light,
                describe_window(panel),
                panel.canBecomeKeyWindow(),
                panel.isKeyWindow(),
                panel.ignoresMouseEvents(),
                panel.isOpaque(),
                panel.styleMask().contains(NSWindowStyleMask::NonactivatingPanel),
            )
        }
    })
}
