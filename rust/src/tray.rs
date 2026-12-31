//! The tray, with no UI toolkit in the process: a StatusNotifierItem over
//! D-Bus on Linux, `Shell_NotifyIcon` on Windows, an `NSStatusItem` on macOS.
//! The mark is the app's own silhouette, painted in an ink that suits the
//! panel (ADR 0006, ADR 0014), or handed to the menu bar as a mask on macOS;
//! shape, not colour, says state.

#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "linux")]
mod sni;
#[cfg(windows)]
mod win32;

#[cfg(target_os = "macos")]
pub use darwin::Tray;
#[cfg(target_os = "linux")]
pub use sni::Tray;
#[cfg(windows)]
pub use win32::Tray;

use std::io::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ready,
    Paused,
    Attention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TogglePause,
    ToggleCleanup,
    ToggleAutostart,
    CancelDownload,
    AskPermission,
    OpenSettings,
    OpenHistory,
    /// "Finish setup…": the wizard again, after it was cancelled.
    RunSetup,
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

const READY: [&[u8]; 5] = [
    mark_png!("ready", "16"),
    mark_png!("ready", "20"),
    mark_png!("ready", "24"),
    mark_png!("ready", "32"),
    mark_png!("ready", "48"),
];
const PAUSED: [&[u8]; 5] = [
    mark_png!("paused", "16"),
    mark_png!("paused", "20"),
    mark_png!("paused", "24"),
    mark_png!("paused", "32"),
    mark_png!("paused", "48"),
];
const ATTENTION: [&[u8]; 5] = [
    mark_png!("attention", "16"),
    mark_png!("attention", "20"),
    mark_png!("attention", "24"),
    mark_png!("attention", "32"),
    mark_png!("attention", "48"),
];

/// What the tray shows. The resident process edits it; the transport draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub mark: Mark,
    /// The disabled first line of the menu.
    pub status: String,
    /// What hovering over the mark says.
    pub tooltip: String,
    pub paused: bool,
    pub cleanup: bool,
    /// Whether Cadent runs at login, and what that is called here. `None`
    /// where the platform has no such thing.
    pub autostart: Option<(&'static str, bool)>,
    pub downloading: bool,
    pub permission_owed: bool,
    /// The first-run wizard was left before it finished.
    pub setup_owed: bool,
}

/// What a notification is about, which decides its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Information,
    Warning,
}

impl View {
    pub(crate) fn starting() -> View {
        View {
            mark: Mark::Attention,
            status: "Cadent — starting".into(),
            tooltip: "Cadent — starting".into(),
            paused: false,
            cleanup: false,
            autostart: None,
            downloading: false,
            permission_owed: false,
            setup_owed: false,
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn pause_label(&self) -> &'static str {
        if self.paused {
            "Resume dictation"
        } else {
            "Pause dictation"
        }
    }
}

/// Where the tray has no notification of its own yet, the words go to the
/// log. Windows shows them from its icon.
#[cfg(not(windows))]
impl Tray {
    pub fn notify(&self, title: &str, body: &str, tone: Tone) {
        #[cfg(target_os = "linux")]
        crate::platform::linux::notify(title, body, tone == Tone::Warning);
        #[cfg(not(target_os = "linux"))]
        crate::info!("notice ({tone:?}): {title}: {body}");
    }
}

/// One raster of the mark: its silhouette as coverage, with no colour.
pub struct Silhouette {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

impl Mark {
    fn rasters(self) -> &'static [&'static [u8]] {
        match self {
            Mark::Ready => &READY,
            Mark::Paused => &PAUSED,
            Mark::Attention => &ATTENTION,
        }
    }

    /// Every raster of this mark, smallest first.
    pub fn silhouettes(self) -> Vec<Silhouette> {
        self.rasters().iter().filter_map(|png| silhouette(png)).collect()
    }
}

fn silhouette(png_bytes: &[u8]) -> Option<Silhouette> {
    let mut reader = png::Decoder::new(Cursor::new(png_bytes)).read_info().ok()?;
    let mut pixels = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    let channels = frame.color_type.samples();
    if frame.bit_depth != png::BitDepth::Eight || channels % 2 != 0 {
        return None;
    }
    Some(Silhouette {
        width: frame.width,
        height: frame.height,
        alpha: pixels[..frame.buffer_size()]
            .chunks_exact(channels)
            .map(|pixel| pixel[channels - 1])
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_mark_has_a_silhouette() {
        for png in READY.iter().chain(&PAUSED).chain(&ATTENTION) {
            let mark = silhouette(png).expect("the mark decodes");
            assert_eq!(mark.alpha.len() as u32, mark.width * mark.height);
            assert!(mark.alpha.iter().any(|a| *a > 0), "the mark has ink");
            assert!(mark.alpha.contains(&0), "the mark has holes");
        }
    }

    #[test]
    fn the_rasters_come_smallest_first() {
        for mark in [Mark::Ready, Mark::Paused, Mark::Attention] {
            let widths: Vec<u32> = mark
                .rasters()
                .iter()
                .map(|png| silhouette(png).unwrap().width)
                .collect();
            assert_eq!(widths, vec![16, 20, 24, 32, 48]);
        }
    }
}
