//! The tray: a StatusNotifierItem registered over D-Bus, with no UI toolkit in
//! the process. The mark is the app's own silhouette, painted here in an ink
//! that suits the panel (ADR 0006, ADR 0014); shape, not colour, says state.

use ksni::blocking::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};
use std::io::Cursor;
use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ready,
    Paused,
    Attention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TogglePause,
    AskPermission,
    Quit,
}

macro_rules! mark_png {
    ($state:literal, $size:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../packaging/icons/png/mark-",
            $state,
            "-",
            $size,
            ".png"
        ))
    };
}

const READY: [&[u8]; 3] = [
    mark_png!("ready", "24"),
    mark_png!("ready", "32"),
    mark_png!("ready", "48"),
];
const PAUSED: [&[u8]; 3] = [
    mark_png!("paused", "24"),
    mark_png!("paused", "32"),
    mark_png!("paused", "48"),
];
const ATTENTION: [&[u8]; 3] = [
    mark_png!("attention", "24"),
    mark_png!("attention", "32"),
    mark_png!("attention", "48"),
];

/// One raster of the mark as ARGB32 in network byte order: the PNG's alpha,
/// filled with the ink.
fn painted(png_bytes: &[u8], ink: u8) -> Option<ksni::Icon> {
    let mut reader = png::Decoder::new(Cursor::new(png_bytes)).read_info().ok()?;
    let mut pixels = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    let channels = frame.color_type.samples();
    if frame.bit_depth != png::BitDepth::Eight || channels % 2 != 0 {
        return None;
    }
    let mut data = Vec::with_capacity((frame.width * frame.height * 4) as usize);
    for pixel in pixels[..frame.buffer_size()].chunks_exact(channels) {
        data.extend_from_slice(&[pixel[channels - 1], ink, ink, ink]);
    }
    Some(ksni::Icon {
        width: frame.width as i32,
        height: frame.height as i32,
        data,
    })
}

pub struct View {
    pub mark: Mark,
    pub status: String,
    pub paused: bool,
    pub permission_owed: bool,
    pub ink_is_dark: bool,
    commands: Sender<Command>,
}

impl ksni::Tray for View {
    fn id(&self) -> String {
        "com.mikeallisonjs.cadent".into()
    }

    fn title(&self) -> String {
        format!("Cadent: {}", self.status)
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let rasters = match self.mark {
            Mark::Ready => READY,
            Mark::Paused => PAUSED,
            Mark::Attention => ATTENTION,
        };
        let ink = if self.ink_is_dark { 0x00 } else { 0xFF };
        rasters.iter().filter_map(|png| painted(png, ink)).collect()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Cadent".into(),
            description: self.status.clone(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let send = |command: Command| {
            Box::new(move |view: &mut View, _token: Option<String>| {
                let _ = view.commands.send(command);
            })
        };
        let mut items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: self.status.clone(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: if self.paused {
                    "Resume dictation".into()
                } else {
                    "Pause dictation".into()
                },
                activate: send(Command::TogglePause),
                ..Default::default()
            }
            .into(),
        ];
        if self.permission_owed {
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
    handle: Option<ksni::blocking::Handle<View>>,
}

impl Tray {
    pub fn spawn(ink_is_dark: bool, commands: Sender<Command>) -> Tray {
        let view = View {
            mark: Mark::Attention,
            status: "Starting".into(),
            paused: false,
            permission_owed: false,
            ink_is_dark,
            commands,
        };
        match view.assume_sni_available(true).spawn() {
            Ok(handle) => Tray { handle: Some(handle) },
            Err(e) => {
                crate::warn!("no tray: {e}");
                Tray { handle: None }
            }
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut View) + Send + 'static) {
        if let Some(handle) = &self.handle {
            handle.update(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_mark_paints() {
        for png in READY.iter().chain(&PAUSED).chain(&ATTENTION) {
            let icon = painted(png, 0xFF).expect("the mark decodes");
            assert_eq!(icon.data.len() as i32, icon.width * icon.height * 4);
            assert!(icon.data.chunks_exact(4).any(|p| p[0] > 0), "the mark has ink");
            assert!(icon.data.chunks_exact(4).any(|p| p[0] == 0), "the mark has holes");
            assert!(icon.data.chunks_exact(4).all(|p| p[1] == 0xFF));
        }
    }
}
