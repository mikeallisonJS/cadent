//! What Cadent shows on macOS, all of it on the main thread: the status item
//! with its menu, and the overlay pill.
//!
//! The mark goes to the menu bar as a template image, so macOS picks the ink
//! (ADR 0006). The pill is a panel that never takes the focus and lets every
//! click through.

use crate::platform::{Pill, PillState};
use crate::tray::{Command, Mark, Silhouette, View};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSBitmapImageFileType, NSBitmapImageRep, NSColor,
    NSDeviceRGBColorSpace, NSImage, NSMenu, NSMenuItem, NSPanel, NSScreen, NSStatusBar, NSStatusItem,
    NSStatusWindowLevel, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSObject, NSPoint, NSRect, NSSize, NSString};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::mpsc::Sender;

/// The side of the mark in the menu bar, in points.
const MARK_POINTS: f64 = 18.0;
const SQUARE_STATUS_ITEM: f64 = -2.0;

const PILL_WIDTH: f64 = 72.0;
const PILL_HEIGHT: f64 = 28.0;
const PILL_ABOVE_DOCK: f64 = 24.0;

/// Run `work` on the main thread, soon. Nothing happens in a process that
/// has no AppKit loop, which is every test.
fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            work(mtm);
        }
    });
}

struct Shown {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    target: Retained<MenuTarget>,
    view: View,
    drawn: Option<Mark>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static COMMANDS: RefCell<Option<Sender<Command>>> = const { RefCell::new(None) };
    static PILL: RefCell<Option<(Retained<NSPanel>, Retained<PillView>)>> = const { RefCell::new(None) };
}

fn send(command: Command) {
    COMMANDS.with_borrow(|commands| {
        if let Some(commands) = commands {
            let _ = commands.send(command);
        }
    });
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CadentMenuTarget"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(togglePause:))]
        fn toggle_pause(&self, _sender: Option<&AnyObject>) {
            send(Command::TogglePause);
        }

        #[unsafe(method(toggleCleanup:))]
        fn toggle_cleanup(&self, _sender: Option<&AnyObject>) {
            send(Command::ToggleCleanup);
        }

        #[unsafe(method(cancelDownload:))]
        fn cancel_download(&self, _sender: Option<&AnyObject>) {
            send(Command::CancelDownload);
        }

        #[unsafe(method(askPermission:))]
        fn ask_permission(&self, _sender: Option<&AnyObject>) {
            send(Command::AskPermission);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            send(Command::Quit);
        }
    }
);

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CadentPillView"]
    #[ivars = Cell<PillState>]
    struct PillView;

    impl PillView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.bounds();
            let (w, h) = (bounds.size.width, bounds.size.height);
            NSColor::colorWithSRGBRed_green_blue_alpha(0.11, 0.11, 0.13, 0.92).setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, h / 2.0, h / 2.0).fill();
            for (centre, radius, colour) in pill_dots(self.ivars().get(), w, h) {
                NSColor::colorWithSRGBRed_green_blue_alpha(colour[0], colour[1], colour[2], 1.0).setFill();
                NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
                    NSPoint::new(centre - radius, h / 2.0 - radius),
                    NSSize::new(radius * 2.0, radius * 2.0),
                ))
                .fill();
            }
        }
    }
);

/// The dots of a pill `w` by `h`: one red dot while recording, three grey
/// ones while the text is on its way. Shape says which, as it does in the
/// tray, and the sizes are the ones the Windows pill is painted with.
pub(crate) fn pill_dots(state: PillState, w: f64, h: f64) -> Vec<(f64, f64, [f64; 3])> {
    match state {
        PillState::Hidden => Vec::new(),
        PillState::Recording => vec![(w / 2.0, h * 0.21, [0.90, 0.29, 0.29])],
        PillState::Working => [-1.0, 0.0, 1.0]
            .iter()
            .map(|step| (w / 2.0 + step * h * 0.36, h * 0.11, [0.72, 0.72, 0.76]))
            .collect(),
    }
}

/// A silhouette as premultiplied RGBA: black at the mark's coverage, which is
/// all a template image is read for.
pub(crate) fn template_pixels(mark: &Silhouette) -> Vec<u8> {
    mark.alpha.iter().flat_map(|alpha| [0, 0, 0, *alpha]).collect()
}

fn template_image(mark: Mark) -> Retained<NSImage> {
    let size = NSSize::new(MARK_POINTS, MARK_POINTS);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    for raster in mark.silhouettes() {
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                raster.width as isize,
                raster.height as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                raster.width as isize * 4,
                32,
            )
        };
        let Some(rep) = rep else { continue };
        let pixels = template_pixels(&raster);
        unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), rep.bitmapData(), pixels.len()) };
        rep.setSize(size);
        image.addRepresentation(&rep);
    }
    image.setTemplate(true);
    image
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::new(),
        )
    }
}

fn draw(mtm: MainThreadMarker, shown: &mut Shown) {
    let view = &shown.view;
    if let Some(button) = shown.item.button(mtm) {
        if shown.drawn != Some(view.mark) {
            button.setImage(Some(&template_image(view.mark)));
            shown.drawn = Some(view.mark);
        }
        button.setToolTip(Some(&NSString::from_str(&view.tooltip)));
    }
    let menu = &shown.menu;
    menu.removeAllItems();
    let status = menu_item(mtm, &view.status, None);
    status.setEnabled(false);
    menu.addItem(&status);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let cleanup = if view.cleanup {
        "Stop cleaning up transcripts (AI)"
    } else {
        "Clean up transcripts (AI)"
    };
    let mut actions = vec![
        (view.pause_label(), sel!(togglePause:)),
        (cleanup, sel!(toggleCleanup:)),
    ];
    if view.downloading {
        actions.push(("Cancel download", sel!(cancelDownload:)));
    }
    if view.permission_owed {
        actions.push(("Open System Settings", sel!(askPermission:)));
    }
    actions.push(("Quit Cadent", sel!(quit:)));
    for (title, action) in actions {
        if title == "Quit Cadent" {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let item = menu_item(mtm, title, Some(action));
        unsafe { item.setTarget(Some(&shown.target)) };
        menu.addItem(&item);
    }
}

pub(crate) fn show_tray(view: View, commands: Sender<Command>) {
    on_main(move |mtm| {
        COMMANDS.set(Some(commands));
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(SQUARE_STATUS_ITEM);
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        item.setMenu(Some(&menu));
        let target: Retained<MenuTarget> = unsafe { msg_send![MenuTarget::alloc(mtm), init] };
        let mut shown = Shown {
            item,
            menu,
            target,
            view,
            drawn: None,
        };
        draw(mtm, &mut shown);
        crate::info!("tray: status item made, visible={}", shown.item.isVisible());
        SHOWN.set(Some(shown));
    });
}

pub(crate) fn change_view(change: impl FnOnce(&mut View) + Send + 'static) {
    on_main(move |mtm| {
        SHOWN.with_borrow_mut(|shown| {
            if let Some(shown) = shown {
                change(&mut shown.view);
                draw(mtm, shown);
            }
        });
    });
}

pub(crate) fn hide_tray() {
    on_main(|_| {
        if let Some(shown) = SHOWN.take() {
            NSStatusBar::systemStatusBar().removeStatusItem(&shown.item);
        }
    });
}

fn make_pill(mtm: MainThreadMarker) -> (Retained<NSPanel>, Retained<PillView>) {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(PILL_WIDTH, PILL_HEIGHT));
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
    let view = PillView::alloc(mtm).set_ivars(Cell::new(PillState::Hidden));
    let view: Retained<PillView> = unsafe { msg_send![super(view), initWithFrame: frame] };
    panel.setContentView(Some(&view));
    (panel, view)
}

fn draw_pill(mtm: MainThreadMarker, state: PillState) {
    PILL.with_borrow_mut(|pill| {
        if state == PillState::Hidden {
            if let Some((panel, view)) = pill {
                view.ivars().set(state);
                panel.orderOut(None);
            }
            return;
        }
        let (panel, view) = pill.get_or_insert_with(|| make_pill(mtm));
        if let Some(screen) = NSScreen::mainScreen(mtm) {
            let area = screen.visibleFrame();
            panel.setFrameOrigin(NSPoint::new(
                area.origin.x + (area.size.width - PILL_WIDTH) / 2.0,
                area.origin.y + PILL_ABOVE_DOCK,
            ));
        }
        view.ivars().set(state);
        view.setNeedsDisplay(true);
        panel.orderFrontRegardless();
    });
}

pub struct DarwinPill;

impl Pill for DarwinPill {
    fn show(&self, state: PillState) {
        on_main(move |mtm| draw_pill(mtm, state));
    }
}

/// Save a view's own drawing as a PNG: what AppKit paints for it, without
/// reading the screen.
fn save_drawing(view: &NSView, path: &Path) {
    let bounds = view.bounds();
    let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(bounds) else {
        return;
    };
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    let png =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
    if let Some(png) = png {
        let _ = std::fs::write(path, png.to_vec());
    }
}

/// A window as AppKit and the window server have it: its frame, and whether
/// any part of it is on screen with nothing over it.
fn describe_window(window: &NSWindow) -> String {
    let frame = window.frame();
    format!(
        "window={} x={:.0} y={:.0} w={:.0} h={:.0} level={} visible={} unobscured_on_screen={}",
        window.windowNumber(),
        frame.origin.x,
        frame.origin.y,
        frame.size.width,
        frame.size.height,
        window.level(),
        window.isVisible(),
        window.occlusionState().contains(NSWindowOcclusionState::Visible),
    )
}

/// The status item, for the test driver.
pub(crate) fn describe_tray(mtm: MainThreadMarker, pictures: Option<&Path>) -> String {
    SHOWN.with_borrow(|shown| {
        let Some(shown) = shown else {
            return "tray: not shown".to_string();
        };
        let Some(button) = shown.item.button(mtm) else {
            return "tray: no button".to_string();
        };
        if let Some(dir) = pictures {
            save_drawing(
                &button,
                &dir.join(format!("tray-{:?}.png", shown.view.mark).to_lowercase()),
            );
        }
        format!(
            "tray: mark={:?} item_visible={} template={} {}",
            shown.view.mark,
            shown.item.isVisible(),
            button.image().map(|image| image.isTemplate()).unwrap_or(false),
            button
                .window()
                .map(|window| describe_window(&window))
                .unwrap_or_else(|| "no window".into()),
        )
    })
}

/// The pill, for the test driver: where it is, whether it is on screen, and
/// that it can neither take the focus nor a click.
pub(crate) fn describe_pill(_mtm: MainThreadMarker, pictures: Option<&Path>) -> String {
    PILL.with_borrow(|pill| match pill {
        None => "pill: never shown".to_string(),
        Some((panel, view)) => {
            let state = view.ivars().get();
            if let (Some(dir), true) = (pictures, state != PillState::Hidden) {
                save_drawing(view, &dir.join(format!("pill-{state:?}.png").to_lowercase()));
            }
            format!(
                "pill: state={state:?} {} can_become_key={} is_key={} ignores_mouse={} opaque={} nonactivating={}",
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

pub(crate) fn pill_for_tests(mtm: MainThreadMarker, state: PillState) {
    draw_pill(mtm, state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_goes_to_the_menu_bar_as_a_mask() {
        for mark in [Mark::Ready, Mark::Paused, Mark::Attention] {
            for raster in mark.silhouettes() {
                let pixels = template_pixels(&raster);
                assert_eq!(pixels.len() as u32, raster.width * raster.height * 4);
                for (pixel, alpha) in pixels.chunks_exact(4).zip(&raster.alpha) {
                    assert_eq!(pixel, [0, 0, 0, *alpha]);
                }
            }
        }
    }

    #[test]
    fn the_image_is_a_template_with_every_raster() {
        let image = template_image(Mark::Ready);
        assert!(image.isTemplate());
        assert_eq!(image.size(), NSSize::new(MARK_POINTS, MARK_POINTS));
        let widths: Vec<isize> = image
            .representations()
            .iter()
            .map(|rep| rep.pixelsWide())
            .collect();
        assert_eq!(widths, vec![16, 20, 24, 32, 48]);
    }

    #[test]
    fn the_pill_says_its_state_by_shape() {
        assert!(pill_dots(PillState::Hidden, PILL_WIDTH, PILL_HEIGHT).is_empty());
        let recording = pill_dots(PillState::Recording, PILL_WIDTH, PILL_HEIGHT);
        assert_eq!(recording.len(), 1);
        assert_eq!(recording[0].0, PILL_WIDTH / 2.0);
        let working = pill_dots(PillState::Working, PILL_WIDTH, PILL_HEIGHT);
        assert_eq!(working.len(), 3);
        assert!(working.iter().all(|dot| dot.1 < recording[0].1));
        assert!(
            working[0].0 - working[0].1 > PILL_HEIGHT / 2.0,
            "the dots stay inside the capsule's straight part"
        );
    }
}
