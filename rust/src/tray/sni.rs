//! The Linux transport: a StatusNotifierItem registered over D-Bus.

use super::{silhouette, Command, View};
use ksni::blocking::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};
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
        "com.mikeallisonjs.cadent".into()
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
        let send = |command: Command| {
            Box::new(move |item: &mut Item, _token: Option<String>| {
                let _ = item.commands.send(command);
            })
        };
        let mut items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: self.view.status.clone(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: self.view.pause_label().into(),
                activate: send(Command::TogglePause),
                ..Default::default()
            }
            .into(),
        ];
        items.insert(
            2,
            StandardItem {
                label: if self.view.cleanup {
                    "Stop cleaning up transcripts (AI)".into()
                } else {
                    "Clean up transcripts (AI)".into()
                },
                activate: send(Command::ToggleCleanup),
                ..Default::default()
            }
            .into(),
        );
        if self.view.downloading {
            items.push(
                StandardItem {
                    label: "Cancel download".into(),
                    activate: send(Command::CancelDownload),
                    ..Default::default()
                }
                .into(),
            );
        }
        if self.view.permission_owed {
            items.push(
                StandardItem {
                    label: "Ask my desktop".into(),
                    activate: send(Command::AskPermission),
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit Cadent".into(),
                activate: send(Command::Quit),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

pub struct Tray {
    handle: Option<ksni::blocking::Handle<Item>>,
}

impl Tray {
    pub fn spawn(ink_is_dark: bool, commands: Sender<Command>) -> Tray {
        let item = Item {
            view: View::starting(),
            ink_is_dark,
            commands,
        };
        match item.assume_sni_available(true).spawn() {
            Ok(handle) => Tray { handle: Some(handle) },
            Err(e) => {
                crate::warn!("no tray: {e}");
                Tray { handle: None }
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
