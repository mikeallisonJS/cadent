//! The macOS transport: a status item in the menu bar, kept on the main
//! thread. A click opens the menu, as every menu-bar item does.

use super::{Command, View};
use crate::platform::darwin::shell;
use std::sync::mpsc::Sender;

pub struct Tray;

impl Tray {
    /// The ink is not taken from the caller: the mark is a template image,
    /// and the menu bar paints it (ADR 0006).
    pub fn spawn(_ink_is_dark: bool, commands: Sender<Command>) -> Tray {
        shell::show_tray(View::starting(), commands);
        Tray
    }

    pub fn update(&self, change: impl FnOnce(&mut View) + Send + 'static) {
        shell::change_view(change);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        shell::hide_tray();
    }
}
