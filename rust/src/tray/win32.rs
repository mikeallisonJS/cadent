//! The Windows transport: an icon in the notification area, kept by the
//! shell thread. A click pauses or resumes; a right click opens the menu.

use super::{Command, View};
use crate::platform::win32::shell;
use std::sync::mpsc::Sender;

pub struct Tray {
    shown: bool,
}

impl Tray {
    /// The ink is not taken from the caller: the shell thread reads the
    /// taskbar's colour mode each time it paints, so the mark follows a
    /// change made while Cadent runs (ADR 0006).
    pub fn spawn(_ink_is_dark: bool, commands: Sender<Command>) -> Tray {
        Tray {
            shown: shell::show_tray(View::starting(), commands),
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut View) + Send + 'static) {
        if self.shown {
            shell::change_view(change);
        }
    }
}

impl Tray {
    pub fn notify(&self, title: &str, body: &str, tone: super::Tone) {
        shell::notify(title, body, tone);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.shown {
            shell::hide_tray();
        }
    }
}
