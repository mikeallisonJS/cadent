//! The status item and its menu, kept on the main thread.
//!
//! The mark goes to the menu bar as a template image, so macOS picks the ink
//! (ADR 0006). The menu is today's, in today's order, with ticks for what is
//! switched on.

use crate::tray::{Command, Mark, Silhouette, View};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem, NSView, NSWindow, NSWindowOcclusionState,
};
use objc2_foundation::{NSDictionary, NSObject, NSSize, NSString};
use std::cell::RefCell;
use std::path::Path;
use std::sync::mpsc::Sender;

/// The side of the mark in the menu bar, in points.
const MARK_POINTS: f64 = 18.0;
const SQUARE_STATUS_ITEM: f64 = -2.0;

/// Run `work` on the main thread, soon. Nothing happens in a process that
/// has no AppKit loop, which is every test.
pub(crate) fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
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

        #[unsafe(method(toggleAutostart:))]
        fn toggle_autostart(&self, _sender: Option<&AnyObject>) {
            send(Command::ToggleAutostart);
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            send(Command::OpenSettings);
        }

        #[unsafe(method(openHistory:))]
        fn open_history(&self, _sender: Option<&AnyObject>) {
            send(Command::OpenHistory);
        }

        #[unsafe(method(runSetup:))]
        fn run_setup(&self, _sender: Option<&AnyObject>) {
            send(Command::RunSetup);
        }

        #[unsafe(method(showAbout:))]
        fn show_about(&self, _sender: Option<&AnyObject>) {
            unsafe { libc::kill(libc::getpid(), super::login::ABOUT_SIGNAL) };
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
    for entry in menu_entries(&shown.view, crate::uihost::window_executable().is_file()) {
        let item = match entry {
            Entry::Separator => NSMenuItem::separatorItem(mtm),
            Entry::Status(text) => {
                let item = menu_item(mtm, &text, None);
                item.setEnabled(false);
                item
            }
            Entry::About => {
                let item = menu_item(mtm, "About Cadent…", Some(sel!(showAbout:)));
                unsafe { item.setTarget(Some(&shown.target)) };
                item
            }
            Entry::Action(title, command, ticked) => {
                let item = menu_item(mtm, title, Some(selector_for(command)));
                unsafe { item.setTarget(Some(&shown.target)) };
                item.setState(if ticked { 1 } else { 0 });
                item
            }
        };
        menu.addItem(&item);
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Entry {
    Status(String),
    Separator,
    /// A title, what choosing it asks for, and whether it carries a tick.
    Action(&'static str, Command, bool),
    /// "About Cadent…": the settings window on its About page. Not one of
    /// the tray's commands, so the process tells itself, as on Windows.
    About,
}

/// The menu, in today's order: the status line, "Finish setup…" while the
/// wizard is owed, cleanup and pause as ticks, the two windows where they
/// are installed, the way to the Accessibility grant while it is owed, start
/// at login, and quit.
pub(crate) fn menu_entries(view: &View, windows_installed: bool) -> Vec<Entry> {
    let mut entries = vec![Entry::Status(view.status.clone()), Entry::Separator];
    if view.setup_owed {
        entries.push(Entry::Action("Finish setup…", Command::RunSetup, false));
    }
    entries.push(Entry::Action(
        "Clean up transcripts (AI)",
        Command::ToggleCleanup,
        view.cleanup,
    ));
    entries.push(Entry::Action(
        "Pause dictation",
        Command::TogglePause,
        view.paused,
    ));
    if view.downloading {
        entries.push(Entry::Action("Cancel download", Command::CancelDownload, false));
    }
    if view.permission_owed {
        entries.push(Entry::Action(
            "Open System Settings",
            Command::AskPermission,
            false,
        ));
    }
    if windows_installed {
        entries.push(Entry::Separator);
        entries.push(Entry::Action("Settings…", Command::OpenSettings, false));
        entries.push(Entry::Action("History…", Command::OpenHistory, false));
        entries.push(Entry::About);
    }
    if let Some((label, enabled)) = view.autostart {
        entries.push(Entry::Separator);
        entries.push(Entry::Action(label, Command::ToggleAutostart, enabled));
    }
    entries.push(Entry::Separator);
    entries.push(Entry::Action("Quit", Command::Quit, false));
    entries
}

fn selector_for(command: Command) -> objc2::runtime::Sel {
    match command {
        Command::TogglePause => sel!(togglePause:),
        Command::ToggleCleanup => sel!(toggleCleanup:),
        Command::ToggleAutostart => sel!(toggleAutostart:),
        Command::CancelDownload => sel!(cancelDownload:),
        Command::AskPermission => sel!(askPermission:),
        Command::OpenSettings => sel!(openSettings:),
        Command::OpenHistory => sel!(openHistory:),
        Command::RunSetup => sel!(runSetup:),
        Command::Quit => sel!(quit:),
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

/// Save a view's own drawing as a PNG: what AppKit paints for it, without
/// reading the screen.
pub(crate) fn save_drawing(view: &NSView, path: &Path) {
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
pub(crate) fn describe_window(window: &NSWindow) -> String {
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

    fn view() -> View {
        View {
            status: "Cadent — ready".into(),
            ..View::starting()
        }
    }

    #[test]
    fn the_menu_is_todays_in_todays_order() {
        let titles = |view: &View, windows: bool| -> Vec<String> {
            menu_entries(view, windows)
                .into_iter()
                .map(|entry| match entry {
                    Entry::Status(text) => text,
                    Entry::Separator => "-".into(),
                    Entry::About => "About Cadent…".into(),
                    Entry::Action(title, _, ticked) => format!("{}{title}", if ticked { "✓" } else { "" }),
                })
                .collect()
        };
        assert_eq!(
            titles(&view(), false),
            [
                "Cadent — ready",
                "-",
                "Clean up transcripts (AI)",
                "Pause dictation",
                "-",
                "Quit"
            ]
        );
        let busy = View {
            cleanup: true,
            paused: true,
            downloading: true,
            permission_owed: true,
            setup_owed: true,
            autostart: Some(("Start at login", true)),
            ..view()
        };
        assert_eq!(
            titles(&busy, true),
            [
                "Cadent — ready",
                "-",
                "Finish setup…",
                "✓Clean up transcripts (AI)",
                "✓Pause dictation",
                "Cancel download",
                "Open System Settings",
                "-",
                "Settings…",
                "History…",
                "About Cadent…",
                "-",
                "✓Start at login",
                "-",
                "Quit"
            ]
        );
    }
}
