//! The menu bar a Mac shows while one of Cadent's windows is in front: the
//! application's own menu, Edit and Window.
//!
//! The toolkit draws its own text boxes, so AppKit has nobody to send Cut,
//! Copy or Paste to. Each Edit item therefore hands its command back to the
//! window as the keys a person would have pressed. Close and Minimise go to
//! the window the ordinary way, which is what makes Cmd+W close it.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{NSObject, NSString};
use std::cell::RefCell;

/// What an Edit item asks of the text box that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Edit {
    /// The letter of the command's shortcut, and whether Shift is held.
    pub fn key(self) -> (&'static str, bool) {
        match self {
            Edit::Undo => ("z", false),
            Edit::Redo => ("z", true),
            Edit::Cut => ("x", false),
            Edit::Copy => ("c", false),
            Edit::Paste => ("v", false),
            Edit::SelectAll => ("a", false),
        }
    }
}

type OnEdit = Box<dyn Fn(Edit, bool)>;
type OnAbout = Box<dyn Fn()>;

thread_local! {
    static ON_EDIT: RefCell<Option<OnEdit>> = const { RefCell::new(None) };
    static ON_ABOUT: RefCell<Option<OnAbout>> = const { RefCell::new(None) };
    static TARGET: RefCell<Option<Retained<Target>>> = const { RefCell::new(None) };
}

/// Whether Command is down on the keyboard right now: then the window has
/// seen it go down already, and must not be told so a second time.
fn command_is_held() -> bool {
    NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Command)
}

fn edit(command: Edit) {
    ON_EDIT.with_borrow(|on_edit| {
        if let Some(on_edit) = on_edit {
            on_edit(command, command_is_held());
        }
    });
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CadentWindowMenuTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(cadentUndo:))]
        fn undo(&self, _sender: Option<&AnyObject>) {
            edit(Edit::Undo);
        }

        #[unsafe(method(cadentRedo:))]
        fn redo(&self, _sender: Option<&AnyObject>) {
            edit(Edit::Redo);
        }

        #[unsafe(method(cadentCut:))]
        fn cut(&self, _sender: Option<&AnyObject>) {
            edit(Edit::Cut);
        }

        #[unsafe(method(cadentCopy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            edit(Edit::Copy);
        }

        #[unsafe(method(cadentPaste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            edit(Edit::Paste);
        }

        #[unsafe(method(cadentSelectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            edit(Edit::SelectAll);
        }

        #[unsafe(method(cadentAbout:))]
        fn about(&self, _sender: Option<&AnyObject>) {
            ON_ABOUT.with_borrow(|on_about| {
                if let Some(on_about) = on_about {
                    on_about();
                }
            });
        }
    }
);

/// One line of a menu: a title, what choosing it does, its key, and whether
/// the key takes Shift or Option as well as Command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    Separator,
    /// Sent to Cadent's own target.
    Ours(&'static str, &'static str, &'static str, bool),
    /// Sent down the responder chain: the window, then the application.
    Theirs(&'static str, &'static str, &'static str, bool),
}

/// The three menus, in the order a Mac lays them out. `about` leads to the
/// About page: in the settings window by turning to it, and from the wizard
/// and the history view by asking the resident process for that window. A
/// window opened by hand with no resident process has nobody to ask.
pub fn menus(about: bool) -> Vec<(&'static str, Vec<Line>)> {
    let mut app = Vec::new();
    if about {
        app.extend([
            Line::Ours("About Cadent", "cadentAbout:", "", false),
            Line::Separator,
        ]);
    }
    app.extend([
        Line::Theirs("Hide Cadent", "hide:", "h", false),
        Line::Theirs("Hide Others", "hideOtherApplications:", "h", true),
        Line::Theirs("Show All", "unhideAllApplications:", "", false),
        Line::Separator,
        Line::Theirs("Quit Cadent", "terminate:", "q", false),
    ]);
    vec![
        ("Cadent", app),
        (
            "Edit",
            vec![
                Line::Ours("Undo", "cadentUndo:", "z", false),
                Line::Ours("Redo", "cadentRedo:", "z", true),
                Line::Separator,
                Line::Ours("Cut", "cadentCut:", "x", false),
                Line::Ours("Copy", "cadentCopy:", "c", false),
                Line::Ours("Paste", "cadentPaste:", "v", false),
                Line::Ours("Select All", "cadentSelectAll:", "a", false),
            ],
        ),
        (
            "Window",
            vec![
                Line::Theirs("Close", "performClose:", "w", false),
                Line::Theirs("Minimise", "performMiniaturize:", "m", false),
                Line::Theirs("Zoom", "performZoom:", "", false),
            ],
        ),
    ]
}

fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: &str,
    key: &str,
    target: Option<&Target>,
) -> Retained<NSMenuItem> {
    let action = std::ffi::CString::new(action)
        .map(|name| Sel::register(&name))
        .ok();
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    if let Some(target) = target {
        unsafe { item.setTarget(Some(target)) };
    }
    item
}

/// Put Cadent's menus in the menu bar. `on_edit` is told which command, and
/// whether Command is already held; `on_about` opens the About page.
pub fn install(on_edit: OnEdit, on_about: Option<OnAbout>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let has_about = on_about.is_some();
    ON_EDIT.set(Some(on_edit));
    ON_ABOUT.set(on_about);
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
    let bar = NSMenu::new(mtm);
    let app = NSApplication::sharedApplication(mtm);
    for (title, lines) in menus(has_about) {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for line in lines {
            let entry = match line {
                Line::Separator => NSMenuItem::separatorItem(mtm),
                Line::Ours(title, action, key, also) | Line::Theirs(title, action, key, also) => {
                    let ours = matches!(line, Line::Ours(..)).then_some(&*target);
                    let entry = item(mtm, title, action, key, ours);
                    if also {
                        let extra = if action == "hideOtherApplications:" {
                            NSEventModifierFlags::Option
                        } else {
                            NSEventModifierFlags::Shift
                        };
                        entry.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | extra);
                    }
                    entry
                }
            };
            menu.addItem(&entry);
        }
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&menu));
        bar.addItem(&holder);
        if title == "Window" {
            app.setWindowsMenu(Some(&menu));
        }
    }
    app.setMainMenu(Some(&bar));
    TARGET.set(Some(target));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcuts() -> Vec<(String, &'static str)> {
        menus(true)
            .into_iter()
            .flat_map(|(_, lines)| lines)
            .filter_map(|line| match line {
                Line::Ours(title, _, key, also) | Line::Theirs(title, _, key, also) if !key.is_empty() => {
                    Some((format!("{}{key}", if also { "+" } else { "" }), title))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_menus_are_a_macs_and_command_w_closes() {
        let titles: Vec<&str> = menus(true).iter().map(|(title, _)| *title).collect();
        assert_eq!(titles, ["Cadent", "Edit", "Window"]);
        let window = &menus(true)[2].1;
        assert_eq!(window[0], Line::Theirs("Close", "performClose:", "w", false));
        assert_eq!(
            window[1],
            Line::Theirs("Minimise", "performMiniaturize:", "m", false)
        );
        assert!(matches!(menus(true)[0].1[0], Line::Ours("About Cadent", ..)));
        assert!(!menus(false)[0]
            .1
            .iter()
            .any(|line| matches!(line, Line::Ours("About Cadent", ..))));
    }

    #[test]
    fn no_two_items_share_a_shortcut_and_every_edit_item_is_cadents_to_answer() {
        let keys = shortcuts();
        let mut seen = std::collections::HashSet::new();
        for (key, title) in &keys {
            assert!(seen.insert(key.clone()), "{title} repeats {key}");
        }
        assert!(menus(false)[1]
            .1
            .iter()
            .all(|line| matches!(line, Line::Ours(..) | Line::Separator)));
        for (command, title) in [
            (Edit::Undo, "Undo"),
            (Edit::Redo, "Redo"),
            (Edit::Cut, "Cut"),
            (Edit::Copy, "Copy"),
            (Edit::Paste, "Paste"),
            (Edit::SelectAll, "Select All"),
        ] {
            let (letter, shift) = command.key();
            let wanted = format!("{}{letter}", if shift { "+" } else { "" });
            assert!(keys.contains(&(wanted, title)), "{title}");
        }
    }
}
