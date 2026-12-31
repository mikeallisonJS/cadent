//! The pill on screen: a panel that never takes the focus and lets every
//! click through. What a frame looks like is `pilldraw`'s, the same pixels
//! Windows and X11 show; this file owns the panel, draws a label's letters
//! for it, and moves the pill through `pill::Motion`: it fades in and out
//! and changes width as today's does, unless Reduce Motion is on.

use super::shell::{describe_window, on_main, save_drawing};
use crate::audio::Level;
use crate::pill::{self, Frame, LabelStyle, Meter, Motion, State};
use crate::pilldraw::{self, label_room, layout, painted, Bars, Label, DARK, LIGHT};
use crate::platform::{Pill, PillState};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBitmapImageRep, NSColor, NSColorSpace, NSDeviceRGBColorSpace,
    NSDeviceWhiteColorSpace, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext,
    NSPanel, NSRectFill, NSScreen, NSStatusWindowLevel, NSStringDrawing, NSView, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const FONT_POINTS: f64 = 13.0;
const FRAME_MS: u64 = 16;

/// The display the pill came up on: its work area in points, and how many
/// pixels it gives a point.
#[derive(Clone, Copy)]
struct Placed {
    area: NSRect,
    scale: f32,
}

struct Overlay {
    panel: Retained<NSPanel>,
    view: Retained<PillView>,
    placed: Option<Placed>,
    last_tick: Instant,
    frame: Frame,
    bars: Bars,
    label_text: String,
    label: Option<Label>,
    light: bool,
    motion: Motion,
    /// Hidden, and still fading away.
    leaving: bool,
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

/// Whether the pill's clock is running, and which clock it is. It runs only
/// while something moves, so a still or hidden pill costs nothing.
static TICKING: AtomicBool = AtomicBool::new(false);
static CLOCK: AtomicU64 = AtomicU64::new(0);

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn label_attributes(bold: bool, scale: f32) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
    let points = FONT_POINTS * scale as f64;
    let font = if bold {
        NSFont::boldSystemFontOfSize(points)
    } else {
        NSFont::systemFontOfSize(points)
    };
    let ink = NSColor::whiteColor();
    let keys: [&NSAttributedStringKey; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [&font, &ink];
    NSDictionary::from_slices(&keys, &values)
}

/// A bitmap AppKit allocates, of one grey or four colour bytes to a pixel.
fn bitmap(width: usize, height: usize, grey: bool) -> Option<Retained<NSBitmapImageRep>> {
    let samples = if grey { 1 } else { 4 };
    unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            samples,
            !grey,
            false,
            if grey { NSDeviceWhiteColorSpace } else { NSDeviceRGBColorSpace },
            (width * samples as usize) as isize,
            8 * samples,
        )
    }
}

/// The label's letters as coverage, drawn by AppKit in the system font.
fn drawn(text: &str, bold: bool, scale: f32, size: (usize, usize)) -> Option<Label> {
    let (width, height) = size;
    let rep = bitmap(width, height, true)?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    NSColor::blackColor().setFill();
    NSRectFill(rect(0.0, 0.0, width as f64, height as f64));
    unsafe {
        NSString::from_str(text)
            .drawAtPoint_withAttributes(NSPoint::new(0.0, 0.0), Some(&label_attributes(bold, scale)))
    };
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let stride = rep.bytesPerRow() as usize;
    let data = unsafe { std::slice::from_raw_parts(rep.bitmapData(), stride * height) };
    let coverage = data
        .chunks(stride)
        .flat_map(|row| &row[..width])
        .copied()
        .collect();
    Some(Label {
        width,
        height,
        coverage,
    })
}

fn measured(text: &str, bold: bool, scale: f32) -> (usize, usize) {
    let size = unsafe { NSString::from_str(text).sizeWithAttributes(Some(&label_attributes(bold, scale))) };
    (size.width.ceil() as usize, size.height.ceil() as usize)
}

/// A label cut short with an ellipsis until it fits its room.
fn fitted(frame: &Frame, scale: f32) -> (String, Option<Label>) {
    if frame.label.is_empty() {
        return (String::new(), None);
    }
    let bold = frame.label_style != LabelStyle::Muted;
    let room = label_room(frame, scale);
    let mut text = frame.label.clone();
    let mut kept: Vec<char> = frame.label.chars().collect();
    loop {
        let size = measured(&text, bold, scale);
        if size.0 as f32 <= room || kept.len() <= 1 {
            let label = drawn(&text, bold, scale, (size.0.min(room as usize), size.1));
            return (text, label);
        }
        kept.pop();
        text = format!("{}…", kept.iter().collect::<String>().trim_end());
    }
}

/// `pilldraw`'s premultiplied BGRA as an image AppKit draws, in sRGB.
fn image(bgra: &[u8], width: usize, height: usize) -> Option<Retained<NSBitmapImageRep>> {
    let rep = bitmap(width, height, false)?;
    let stride = rep.bytesPerRow() as usize;
    let data = unsafe { std::slice::from_raw_parts_mut(rep.bitmapData(), stride * height) };
    for (row, pixels) in data.chunks_mut(stride).zip(bgra.chunks(width * 4)) {
        for (to, from) in row.chunks_mut(4).zip(pixels.chunks(4)) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
    }
    rep.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())
        .or(Some(rep))
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CadentPillView"]
    #[ivars = RefCell<Option<Retained<NSBitmapImageRep>>>]
    struct PillView;

    impl PillView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if let Some(picture) = self.ivars().borrow().as_ref() {
                picture.drawInRect(self.bounds());
            }
        }
    }
);

fn make(mtm: MainThreadMarker) -> Overlay {
    let frame = rect(0.0, 0.0, pilldraw::MIN_WIDTH as f64, pilldraw::HEIGHT as f64);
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
    let view = PillView::alloc(mtm).set_ivars(RefCell::new(None));
    let view: Retained<PillView> = unsafe { msg_send![super(view), initWithFrame: frame] };
    panel.setContentView(Some(&view));
    Overlay {
        panel,
        view,
        placed: None,
        last_tick: Instant::now(),
        frame: Frame::hidden(),
        bars: Bars::default(),
        label_text: String::new(),
        label: None,
        light: false,
        motion: Motion::default(),
        leaving: false,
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

/// Whether the pill may fade: not with Reduce Motion on. A test says it is
/// on with `CADENT_TEST_REDUCE_MOTION`, as the setting itself is the user's.
fn animations_on() -> bool {
    std::env::var_os("CADENT_TEST_REDUCE_MOTION").is_none()
        && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// The display the pill comes up on: the one with the keyboard focus.
fn display(mtm: MainThreadMarker) -> Option<Placed> {
    let screen = NSScreen::mainScreen(mtm)?;
    Some(Placed {
        area: screen.visibleFrame(),
        scale: screen.backingScaleFactor() as f32,
    })
}

impl Overlay {
    /// Paint the frame as it is at this moment and put the panel where a
    /// pill of this width belongs. `pilldraw` counts pixels down from the
    /// work area's top-left corner; AppKit counts points up from its bottom.
    fn draw(&self) {
        let Some(Placed { area, scale }) = self.placed else {
            return;
        };
        let label_width = self.label.as_ref().map(|label| label.width as f32).unwrap_or(0.0);
        let plan = layout(&self.frame, label_width, scale).at_width(self.motion.width());
        let theme = if self.light { &LIGHT } else { &DARK };
        let pixels = painted(&self.frame, &self.bars, self.label.as_ref(), &plan, scale, theme);
        *self.view.ivars().borrow_mut() = image(&pixels, plan.width as usize, plan.height as usize);
        let anchor = SETTINGS.with_borrow(|s| s.anchor);
        let points = |pixels: i32| pixels as f64 / scale as f64;
        let work = (
            0,
            0,
            (area.size.width * scale as f64).round() as i32,
            (area.size.height * scale as f64).round() as i32,
        );
        let (left, top) = pilldraw::origin(work, anchor, plan.width, plan.height, scale);
        let (width, height) = (points(plan.width), points(plan.height));
        let bottom = area.origin.y + area.size.height - points(top) - height;
        self.panel
            .setFrame_display(rect(area.origin.x + points(left), bottom, width, height), true);
        self.panel.setAlphaValue(self.motion.opacity() as f64);
        self.view.setNeedsDisplay(true);
    }

    fn put_away(&mut self) {
        self.frame = Frame::hidden();
        (self.label_text, self.label) = (String::new(), None);
        self.leaving = false;
        self.placed = None;
        self.panel.orderOut(None);
    }

    fn moving(&self) -> bool {
        self.leaving || self.motion.moving() || (self.frame.visible() && self.frame.meter.is_some())
    }
}

/// One frame of whatever is moving: the meter, the fade, the width.
fn tick(_mtm: MainThreadMarker) {
    OVERLAY.with_borrow_mut(|overlay| {
        let Some(overlay) = overlay else { return };
        let now = Instant::now();
        let elapsed = (now.duration_since(overlay.last_tick).as_secs_f32() * 1000.0).max(1.0);
        overlay.last_tick = now;
        overlay.motion.advance(elapsed);
        if overlay.leaving && overlay.motion.gone() {
            overlay.put_away();
        }
        if let Some(mode) = overlay.frame.meter {
            let heard = SETTINGS.with_borrow(|s| s.level.as_ref().map(Level::get).unwrap_or(0.0));
            overlay.bars.advance(mode, heard, elapsed);
        }
        overlay.draw();
        if !overlay.moving() {
            TICKING.store(false, Ordering::SeqCst);
        }
    });
}

fn start_ticking() {
    if TICKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let mine = CLOCK.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new()
        .name("cadent-pill-clock".into())
        .spawn(move || {
            while TICKING.load(Ordering::SeqCst) && CLOCK.load(Ordering::SeqCst) == mine {
                std::thread::sleep(Duration::from_millis(FRAME_MS));
                on_main(tick);
            }
        });
}

/// Show a frame, or hide the pill. The display is chosen when the pill
/// comes up and kept until it goes, so it does not jump mid-dictation.
pub(crate) fn show(mtm: MainThreadMarker, frame: Frame) {
    OVERLAY.with_borrow_mut(|slot| {
        let animate = animations_on();
        if frame.state == State::Hidden {
            if let Some(overlay) = slot {
                overlay.motion.hide(animate);
                if overlay.motion.gone() {
                    overlay.put_away();
                } else {
                    overlay.leaving = true;
                    overlay.last_tick = Instant::now();
                    start_ticking();
                }
            }
            return;
        }
        let overlay = slot.get_or_insert_with(|| make(mtm));
        let coming_up = overlay.placed.is_none();
        overlay.placed = overlay.placed.or_else(|| display(mtm));
        let Some(Placed { scale, .. }) = overlay.placed else {
            return;
        };
        overlay.light =
            SETTINGS.with_borrow(|s| s.theme == "light" || (s.theme != "dark" && !system_is_dark(mtm)));
        if coming_up || (frame.meter == Some(Meter::Voice) && overlay.frame.state != State::Recording) {
            overlay.bars = Bars::default();
        }
        (overlay.label_text, overlay.label) = fitted(&frame, scale);
        let label_width = overlay
            .label
            .as_ref()
            .map(|label| label.width as f32)
            .unwrap_or(0.0);
        let width = layout(&frame, label_width, scale).width as f32;
        overlay
            .motion
            .show(width, frame.state != State::Recording, animate);
        overlay.frame = frame;
        overlay.leaving = false;
        overlay.last_tick = Instant::now();
        overlay.draw();
        overlay.panel.orderFrontRegardless();
        if overlay.moving() {
            start_ticking();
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

/// The pill, for the test driver: what it shows, where it is, how opaque,
/// whether it is on screen, and that it can neither take the focus nor a
/// click.
pub(crate) fn describe(_mtm: MainThreadMarker, pictures: Option<&Path>, name: &str) -> String {
    OVERLAY.with_borrow(|overlay| match overlay {
        None => "pill: never shown".to_string(),
        Some(overlay) => {
            if let (Some(dir), true) = (pictures, overlay.frame.visible()) {
                save_drawing(&overlay.view, &dir.join(format!("pill-{name}.png")));
            }
            let panel = &overlay.panel;
            format!(
                "pill: {name} state={:?} label={:?} light={} opacity={:.2} {} can_become_key={} is_key={} ignores_mouse={} opaque={} nonactivating={}",
                overlay.frame.state,
                overlay.label_text,
                overlay.light,
                panel.alphaValue(),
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

/// How opaque and how wide the pill is at this moment, for the test driver.
pub(crate) fn opacity_and_width(_mtm: MainThreadMarker) -> (f64, f64) {
    OVERLAY.with_borrow(|overlay| match overlay {
        Some(overlay) if overlay.panel.isVisible() => {
            (overlay.panel.alphaValue(), overlay.panel.frame().size.width)
        }
        _ => (0.0, 0.0),
    })
}
