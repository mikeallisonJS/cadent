//! The Linux transport: a StatusNotifierItem registered over D-Bus.

use super::{silhouette, Command, View};
use crate::platform::desktop_settings::{DesktopSettings, Snapshot};
use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
use std::sync::mpsc::Sender;

/// Panels draw the tray at 22 to 48 pixels; the two smallest rasters are for
/// Windows' 16 and 20 pixel notification area.
const SMALLEST_PANEL_RASTER: u32 = 24;

/// One raster of the mark as ARGB32 in network byte order: the PNG's alpha,
/// filled with the ink.
fn painted(png_bytes: &[u8], ink: u8) -> Option<ksni::Icon> {
    let mark = silhouette(png_bytes).filter(|m| m.width >= SMALLEST_PANEL_RASTER)?;
    Some(ksni::Icon {
        width: mark.width as i32,
        height: mark.height as i32,
        data: mark.alpha.iter().flat_map(|a| [*a, ink, ink, ink]).collect(),
    })
}

struct Item {
    view: View,
    ink_is_dark: bool,
    commands: Sender<Command>,
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        crate::platform::portal::APP_ID.into()
    }

    fn title(&self) -> String {
        self.view.status.clone()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let ink = if self.ink_is_dark { 0x00 } else { 0xFF };
        self.view
            .mark
            .rasters()
            .iter()
            .filter_map(|png| painted(png, ink))
            .collect()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Cadent".into(),
            description: self.view.tooltip.clone(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let windows = crate::uihost::window_executable().is_file();
        entries(&self.view, windows)
            .into_iter()
            .map(|entry| match entry {
                Entry::Status(label) => StandardItem {
                    label,
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                Entry::Separator => MenuItem::Separator,
                Entry::About => StandardItem {
                    label: "About Cadent…".into(),
                    activate: Box::new(|_: &mut Item, _token: Option<String>| {
                        crate::platform::linux::ask(crate::platform::Asked::About);
                    }),
                    ..Default::default()
                }
                .into(),
                Entry::Action(label, command) => StandardItem {
                    label: label.into(),
                    activate: Box::new(move |item: &mut Item, _token: Option<String>| {
                        let _ = item.commands.send(command);
                    }),
                    ..Default::default()
                }
                .into(),
                Entry::Tick(label, checked, command) => CheckmarkItem {
                    label: label.into(),
                    checked,
                    activate: Box::new(move |item: &mut Item, _token: Option<String>| {
                        let _ = item.commands.send(command);
                    }),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

#[derive(Debug, PartialEq)]
enum Entry {
    Status(String),
    Separator,
    Action(&'static str, Command),
    Tick(&'static str, bool, Command),
    /// "About Cadent…": the settings window on its About page, which
    /// carries the toolkit's attribution. Not one of the tray's commands,
    /// as on the other two systems, so it is asked for another way.
    About,
}

/// Today's menu, in today's order: the status line, the two ticks, the
/// windows where there is a program to show them, run at login, and Quit.
/// "Ask my desktop" is the Wayland tiers' own: it is where a portal grant is
/// asked for while there is no wizard.
fn entries(view: &View, windows: bool) -> Vec<Entry> {
    let mut items = vec![Entry::Status(view.status.clone()), Entry::Separator];
    if view.setup_owed && windows {
        items.push(Entry::Action("Finish setup…", Command::RunSetup));
    }
    items.push(Entry::Tick(
        "Clean up transcripts (AI)",
        view.cleanup,
        Command::ToggleCleanup,
    ));
    items.push(Entry::Tick("Pause dictation", view.paused, Command::TogglePause));
    if view.downloading {
        items.push(Entry::Action("Cancel download", Command::CancelDownload));
    }
    if view.permission_owed {
        items.push(Entry::Action("Ask my desktop", Command::AskPermission));
    }
    if windows {
        items.push(Entry::Separator);
        items.push(Entry::Action("Settings…", Command::OpenSettings));
        items.push(Entry::Action("History…", Command::OpenHistory));
        items.push(Entry::About);
    }
    if let Some((label, enabled)) = view.autostart {
        items.push(Entry::Separator);
        items.push(Entry::Tick(label, enabled, Command::ToggleAutostart));
    }
    items.push(Entry::Separator);
    items.push(Entry::Action("Quit", Command::Quit));
    items
}

pub struct Tray {
    handle: Option<ksni::blocking::Handle<Item>>,
    /// Kept so that the ink goes on following the desktop's colour scheme.
    _scheme: Option<DesktopSettings>,
}

/// The ink for a colour scheme: dark on a desktop that asks apps to be
/// light, and light on every other, which is what a panel is unless told.
fn ink_is_dark_under(scheme: &Snapshot) -> bool {
    scheme.light() == Some(true)
}

/// Whether the panel changes with the colour scheme. GNOME's top bar is dark
/// under both, so there the ink stays as it started.
fn panel_follows_the_scheme() -> bool {
    let env = std::env::vars().collect();
    !crate::platform::detect_session(&env)
        .desktops
        .iter()
        .any(|desktop| desktop == "gnome")
}

impl Tray {
    pub fn spawn(ink_is_dark: bool, commands: Sender<Command>) -> Tray {
        let item = Item {
            view: View::starting(),
            ink_is_dark,
            commands,
        };
        match item.assume_sni_available(true).spawn() {
            Ok(handle) => {
                let scheme = panel_follows_the_scheme()
                    .then(|| {
                        let item = handle.clone();
                        DesktopSettings::connect_telling(move |scheme| {
                            let dark = ink_is_dark_under(scheme);
                            item.update(move |item| item.ink_is_dark = dark);
                        })
                        .ok()
                    })
                    .flatten();
                Tray {
                    handle: Some(handle),
                    _scheme: scheme,
                }
            }
            Err(e) => {
                crate::warn!("no tray: {e}");
                Tray {
                    handle: None,
                    _scheme: None,
                }
            }
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut View) + Send + 'static) {
        if let Some(handle) = &self.handle {
            handle.update(move |item| change(&mut item.view));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::Mark;

    #[test]
    fn the_ink_is_dark_only_where_the_desktop_asks_apps_to_be_light() {
        use crate::platform::desktop_settings::Plain;
        let mut scheme = Snapshot::default();
        assert!(!ink_is_dark_under(&scheme));
        scheme.set("org.freedesktop.appearance", "color-scheme", Plain::Number(2.0));
        assert!(ink_is_dark_under(&scheme));
        scheme.set("org.freedesktop.appearance", "color-scheme", Plain::Number(1.0));
        assert!(!ink_is_dark_under(&scheme));
    }

    #[test]
    fn the_menu_is_todays_with_its_ticks() {
        let mut view = View::starting();
        view.status = "Cadent — ready".into();
        view.cleanup = true;
        view.autostart = Some(("Start at login", false));
        assert_eq!(
            entries(&view, false),
            vec![
                Entry::Status("Cadent — ready".into()),
                Entry::Separator,
                Entry::Tick("Clean up transcripts (AI)", true, Command::ToggleCleanup),
                Entry::Tick("Pause dictation", false, Command::TogglePause),
                Entry::Separator,
                Entry::Tick("Start at login", false, Command::ToggleAutostart),
                Entry::Separator,
                Entry::Action("Quit", Command::Quit),
            ]
        );
        view.permission_owed = true;
        view.downloading = true;
        view.setup_owed = true;
        let full = entries(&view, true);
        for label in [
            "Finish setup…",
            "Cancel download",
            "Ask my desktop",
            "Settings…",
            "History…",
        ] {
            assert!(
                full.iter()
                    .any(|e| matches!(e, Entry::Action(l, _) if *l == label)),
                "{label}"
            );
        }
        assert!(!entries(&view, false).contains(&Entry::Action("Settings…", Command::OpenSettings)));
        let history = full
            .iter()
            .position(|e| *e == Entry::Action("History…", Command::OpenHistory))
            .unwrap();
        assert_eq!(
            full[history + 1],
            Entry::About,
            "About is under History, as on the other two"
        );
        assert!(!entries(&view, false).contains(&Entry::About));
    }

    #[test]
    fn the_panel_gets_the_three_larger_rasters_in_one_ink() {
        for mark in [Mark::Ready, Mark::Paused, Mark::Attention] {
            let icons: Vec<ksni::Icon> = mark
                .rasters()
                .iter()
                .filter_map(|png| painted(png, 0xFF))
                .collect();
            assert_eq!(
                icons.iter().map(|i| i.width).collect::<Vec<_>>(),
                vec![24, 32, 48]
            );
            for icon in icons {
                assert_eq!(icon.data.len() as i32, icon.width * icon.height * 4);
                assert!(icon.data.chunks_exact(4).all(|p| p[1] == 0xFF));
            }
        }
    }
}
