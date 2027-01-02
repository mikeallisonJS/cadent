//! What the resident process and one of Cadent's windows say to each other.
//!
//! A window is a process of its own (`uihost.rs` says why). The resident
//! process starts it and talks to it over its standard input and output, one
//! JSON object to a line. Neither side keeps the other's state: `config.json`
//! is still the truth, and `Changed` only says "read it again".

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Window {
    Settings,
    Wizard,
    History,
}

impl Window {
    pub fn as_str(self) -> &'static str {
        match self {
            Window::Settings => "settings",
            Window::Wizard => "wizard",
            Window::History => "history",
        }
    }

    pub fn parse(name: &str) -> Option<Window> {
        [Window::Settings, Window::Wizard, Window::History]
            .into_iter()
            .find(|window| window.as_str() == name)
    }
}

/// What the resident process knows that a window shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    pub speech_ready: bool,
    /// "speech model" or "cleanup model" while one is being fetched.
    pub downloading: Option<String>,
    pub permission_granted: bool,
    pub autostart: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "kebab-case")]
pub enum ToWindow {
    /// Come to the front, on this pane when one is named.
    Show {
        pane: String,
    },
    /// `config.json` was written by someone else.
    Changed,
    Standing(Standing),
    /// A key from the hotkey tap, while the window asked to hear them.
    Key {
        keysym: u32,
        down: bool,
    },
    Download {
        what: String,
        done: u64,
        total: u64,
    },
    Downloaded {
        what: String,
        ok: bool,
        cancelled: bool,
        detail: String,
    },
    /// Running apps as `(name, identity)`, for the "Add app" box.
    Apps {
        apps: Vec<(String, String)>,
    },
    /// What the pill says, for the wizard's last step.
    Pill {
        text: String,
    },
    /// A dictation was written to history.
    Dictated,
    /// The microphone is being recorded from for a dictation, or no longer
    /// is. A window that is listening to it for its meter lets go meanwhile,
    /// as today's app does: a device that only one program can open would
    /// otherwise refuse the dictation.
    Recording {
        on: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "kebab-case")]
pub enum ToResident {
    /// The window is on screen.
    Shown,
    /// The window wrote `config.json`.
    Changed,
    /// Hand the tap's keys to the window, or stop. While they are handed
    /// over, no chord fires.
    Capture {
        on: bool,
    },
    /// Fetch whatever the configured speech model still needs, then load it.
    Download,
    CancelDownload,
    Open {
        window: Window,
        pane: String,
    },
    ListApps,
    AskPermission,
    /// Show the pill while the user moves it, at this fraction of the work
    /// area, or where the config puts it when no place is given.
    PreviewPill {
        on: bool,
        at: Option<(f64, f64)>,
    },
    /// The wizard closed. `complete` is false for a cancel or a skip.
    SetupFinished {
        complete: bool,
    },
    /// Quit Cadent: the settings window's own button, where there is no tray.
    Quit,
}

pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_else(|_| String::from("{}"));
    line.push('\n');
    line
}

/// `None` for a line that is not a message this build knows, which is
/// skipped: an older window and a newer resident must not end each other.
pub fn decode<T: for<'a> Deserialize<'a>>(line: &str) -> Option<T> {
    serde_json::from_str(line.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_is_one_line_and_reads_back() {
        let to_window = [
            ToWindow::Show {
                pane: "hotkeys".into(),
            },
            ToWindow::Changed,
            ToWindow::Standing(Standing {
                speech_ready: true,
                downloading: Some("speech model".into()),
                permission_granted: false,
                autostart: true,
            }),
            ToWindow::Key {
                keysym: 0xFFE3,
                down: true,
            },
            ToWindow::Download {
                what: "speech model".into(),
                done: 5,
                total: 10,
            },
            ToWindow::Downloaded {
                what: "speech model".into(),
                ok: false,
                cancelled: true,
                detail: "line one\nline two".into(),
            },
            ToWindow::Apps {
                apps: vec![("Firefox".into(), "org.mozilla.firefox".into())],
            },
            ToWindow::Pill {
                text: "Listening".into(),
            },
            ToWindow::Dictated,
        ];
        for message in to_window {
            let line = encode(&message);
            assert_eq!(line.matches('\n').count(), 1, "{line}");
            assert_eq!(decode::<ToWindow>(&line), Some(message));
        }
        let to_resident = [
            ToResident::Shown,
            ToResident::Changed,
            ToResident::Capture { on: true },
            ToResident::Download,
            ToResident::CancelDownload,
            ToResident::Open {
                window: Window::Wizard,
                pane: String::new(),
            },
            ToResident::ListApps,
            ToResident::AskPermission,
            ToResident::PreviewPill { on: false, at: None },
            ToResident::PreviewPill {
                on: true,
                at: Some((0.25, 1.0)),
            },
            ToResident::SetupFinished { complete: true },
            ToResident::Quit,
        ];
        for message in to_resident {
            let line = encode(&message);
            assert_eq!(line.matches('\n').count(), 1, "{line}");
            assert_eq!(decode::<ToResident>(&line), Some(message));
        }
    }

    #[test]
    fn a_line_nobody_knows_is_skipped() {
        assert_eq!(decode::<ToResident>("{\"say\":\"dance\"}"), None);
        assert_eq!(decode::<ToWindow>("not json"), None);
        assert_eq!(decode::<ToWindow>(""), None);
    }

    #[test]
    fn a_window_is_named_on_the_command_line() {
        for window in [Window::Settings, Window::Wizard, Window::History] {
            assert_eq!(Window::parse(window.as_str()), Some(window));
        }
        assert_eq!(Window::parse("about"), None);
    }
}
