//! Cadent's windows, as the resident process holds them: at most one process
//! for each window, started when it is asked for and gone when it is closed.
//!
//! **The window owns its own event loop, in its own process, on every OS.**
//! Three reasons, in the order they matter. A toolkit's memory then leaves
//! with the window instead of staying in a process that idles for days. A
//! toolkit that crashes or hangs cannot take the hotkey down with it. And
//! nothing has to share a main thread: AppKit already owns the resident
//! process's on macOS for the status item, and a second loop there would
//! have to be the same loop. The cost is that the two halves talk over a
//! pipe (`link.rs`) rather than call each other.
//!
//! Asking for a window that is already open raises it; it never opens twice.

use crate::link::{self, ToResident, ToWindow, Window};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Arc;

/// One open window.
pub trait Open: Send {
    /// False once the window is gone.
    fn tell(&mut self, message: &ToWindow) -> bool;
}

pub trait Launcher: Send {
    fn launch(&self, window: Window, pane: &str) -> Result<Box<dyn Open>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    Started,
    Raised,
    Failed(String),
}

pub struct Host {
    launcher: Box<dyn Launcher>,
    open: HashMap<Window, Box<dyn Open>>,
}

impl Host {
    pub fn new(launcher: Box<dyn Launcher>) -> Host {
        Host {
            launcher,
            open: HashMap::new(),
        }
    }

    pub fn open(&mut self, window: Window, pane: &str) -> Opened {
        if let Some(open) = self.open.get_mut(&window) {
            if open.tell(&ToWindow::Show {
                pane: pane.to_string(),
            }) {
                return Opened::Raised;
            }
            self.open.remove(&window);
        }
        match self.launcher.launch(window, pane) {
            Ok(open) => {
                self.open.insert(window, open);
                Opened::Started
            }
            Err(e) => Opened::Failed(e),
        }
    }

    pub fn is_open(&self, window: Window) -> bool {
        self.open.contains_key(&window)
    }

    pub fn any_open(&self) -> bool {
        !self.open.is_empty()
    }

    pub fn tell(&mut self, window: Window, message: &ToWindow) {
        if self.open.get_mut(&window).is_some_and(|open| !open.tell(message)) {
            self.open.remove(&window);
        }
    }

    pub fn tell_all(&mut self, message: &ToWindow) {
        self.open.retain(|_, open| open.tell(message));
    }

    pub fn tell_others(&mut self, but: Window, message: &ToWindow) {
        self.open
            .retain(|window, open| *window == but || open.tell(message));
    }

    /// The window's process ended.
    pub fn closed(&mut self, window: Window) {
        self.open.remove(&window);
    }

    /// Close every window. Each one leaves when its pipe closes.
    pub fn close_all(&mut self) {
        self.open.clear();
    }
}

/// What a window said, or `None` when it has gone.
pub type FromWindow = Arc<dyn Fn(Window, Option<ToResident>) + Send + Sync>;

/// Starts `cadent-settings`, which is every window, from beside this
/// executable.
pub struct Processes {
    pub executable: PathBuf,
    pub data_dir: PathBuf,
    pub session: String,
    pub from_window: FromWindow,
}

/// `cadent-settings` next to the running executable, or wherever
/// `CADENT_SETTINGS` says.
pub fn window_executable() -> PathBuf {
    if let Some(path) = std::env::var_os("CADENT_SETTINGS").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    let name = if cfg!(windows) {
        "cadent-settings.exe"
    } else {
        "cadent-settings"
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default()
        .join(name)
}

/// The arguments a window is started with.
pub fn window_arguments(window: Window, pane: &str, data_dir: &Path, session: &str) -> Vec<String> {
    let mut arguments = vec![
        "--data-dir".to_string(),
        data_dir.to_string_lossy().into_owned(),
        "--linked".to_string(),
        "--session".to_string(),
        session.to_string(),
        "--window".to_string(),
        window.as_str().to_string(),
    ];
    if !pane.is_empty() {
        arguments.extend(["--pane".to_string(), pane.to_string()]);
    }
    arguments
}

/// The pipe into the window. Letting go of it is how a window is closed:
/// the window leaves when its input ends.
struct Running {
    stdin: Option<ChildStdin>,
}

impl Open for Running {
    fn tell(&mut self, message: &ToWindow) -> bool {
        let Some(stdin) = &mut self.stdin else {
            return false;
        };
        let sent = stdin
            .write_all(link::encode(message).as_bytes())
            .and_then(|()| stdin.flush())
            .is_ok();
        if !sent {
            self.stdin = None;
        }
        sent
    }
}

impl Launcher for Processes {
    fn launch(&self, window: Window, pane: &str) -> Result<Box<dyn Open>, String> {
        if !self.executable.is_file() {
            return Err(format!(
                "Cadent's windows are not installed: there is no {}.",
                self.executable.display()
            ));
        }
        let mut child = Command::new(&self.executable)
            .args(window_arguments(window, pane, &self.data_dir, &self.session))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start {}: {e}", self.executable.display()))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let from_window = self.from_window.clone();
        let _ = std::thread::Builder::new()
            .name(format!("cadent-window-{}", window.as_str()))
            .spawn(move || {
                if let Some(stdout) = stdout {
                    for line in BufReader::new(stdout).lines() {
                        let Ok(line) = line else {
                            break;
                        };
                        if let Some(message) = link::decode::<ToResident>(&line) {
                            from_window(window, Some(message));
                        }
                    }
                }
                let _ = child.wait();
                from_window(window, None);
            });
        Ok(Box::new(Running { stdin }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Log {
        launched: Vec<(Window, String)>,
        told: Vec<(Window, ToWindow)>,
        gone: Vec<Window>,
        refuse: bool,
    }

    struct Fake(Arc<Mutex<Log>>);

    struct FakeOpen(Window, Arc<Mutex<Log>>);

    impl Open for FakeOpen {
        fn tell(&mut self, message: &ToWindow) -> bool {
            let mut log = self.1.lock().unwrap();
            if log.gone.contains(&self.0) {
                return false;
            }
            log.told.push((self.0, message.clone()));
            true
        }
    }

    impl Launcher for Fake {
        fn launch(&self, window: Window, pane: &str) -> Result<Box<dyn Open>, String> {
            let mut log = self.0.lock().unwrap();
            if log.refuse {
                return Err("no executable".into());
            }
            log.gone.retain(|gone| *gone != window);
            log.launched.push((window, pane.to_string()));
            Ok(Box::new(FakeOpen(window, self.0.clone())))
        }
    }

    fn host() -> (Host, Arc<Mutex<Log>>) {
        let log = Arc::new(Mutex::new(Log::default()));
        (Host::new(Box::new(Fake(log.clone()))), log)
    }

    #[test]
    fn asking_for_an_open_window_raises_it_and_starts_nothing() {
        let (mut host, log) = host();
        assert_eq!(host.open(Window::Settings, "general"), Opened::Started);
        assert_eq!(host.open(Window::Settings, "hotkeys"), Opened::Raised);
        assert_eq!(host.open(Window::Settings, ""), Opened::Raised);
        let log = log.lock().unwrap();
        assert_eq!(log.launched, vec![(Window::Settings, "general".to_string())]);
        assert_eq!(
            log.told,
            vec![
                (
                    Window::Settings,
                    ToWindow::Show {
                        pane: "hotkeys".into()
                    }
                ),
                (Window::Settings, ToWindow::Show { pane: String::new() }),
            ]
        );
    }

    #[test]
    fn each_window_is_a_process_of_its_own() {
        let (mut host, log) = host();
        assert_eq!(host.open(Window::Settings, ""), Opened::Started);
        assert_eq!(host.open(Window::History, ""), Opened::Started);
        assert_eq!(host.open(Window::Wizard, ""), Opened::Started);
        assert_eq!(log.lock().unwrap().launched.len(), 3);
        assert!(host.is_open(Window::History));
    }

    #[test]
    fn a_window_that_was_closed_opens_again() {
        let (mut host, log) = host();
        host.open(Window::Settings, "");
        host.closed(Window::Settings);
        assert!(!host.any_open());
        assert_eq!(host.open(Window::Settings, "history"), Opened::Started);
        assert_eq!(log.lock().unwrap().launched.len(), 2);
    }

    #[test]
    fn a_window_that_died_unnoticed_is_started_again_rather_than_raised() {
        let (mut host, log) = host();
        host.open(Window::Settings, "");
        log.lock().unwrap().gone.push(Window::Settings);
        assert_eq!(host.open(Window::Settings, ""), Opened::Started);
        assert_eq!(log.lock().unwrap().launched.len(), 2);
    }

    #[test]
    fn news_goes_to_every_open_window_and_a_dead_one_is_dropped() {
        let (mut host, log) = host();
        host.open(Window::Settings, "");
        host.open(Window::History, "");
        host.tell_all(&ToWindow::Changed);
        assert_eq!(log.lock().unwrap().told.len(), 2);
        host.tell_others(Window::Settings, &ToWindow::Changed);
        assert_eq!(
            log.lock().unwrap().told.last(),
            Some(&(Window::History, ToWindow::Changed))
        );
        log.lock().unwrap().gone.push(Window::History);
        host.tell_all(&ToWindow::Dictated);
        assert!(!host.is_open(Window::History));
        assert!(host.is_open(Window::Settings));
    }

    #[test]
    fn a_window_that_cannot_start_says_why() {
        let (mut host, log) = host();
        log.lock().unwrap().refuse = true;
        assert_eq!(
            host.open(Window::Settings, ""),
            Opened::Failed("no executable".into())
        );
        assert!(!host.any_open());
    }

    #[test]
    fn a_window_is_told_its_data_directory_and_its_session() {
        let arguments = window_arguments(Window::Settings, "hotkeys", Path::new("/data"), "whole,1,1,1,");
        assert_eq!(
            arguments,
            [
                "--data-dir",
                "/data",
                "--linked",
                "--session",
                "whole,1,1,1,",
                "--window",
                "settings",
                "--pane",
                "hotkeys"
            ]
        );
        assert!(
            !window_arguments(Window::History, "", Path::new("/data"), "").contains(&"--pane".to_string())
        );
    }

    #[test]
    fn a_missing_executable_is_an_error_that_names_it() {
        let launcher = Processes {
            executable: PathBuf::from("/nowhere/cadent-settings"),
            data_dir: PathBuf::from("/data"),
            session: String::new(),
            from_window: Arc::new(|_, _| {}),
        };
        let error = launcher.launch(Window::Settings, "").err().unwrap();
        assert!(error.contains("cadent-settings"), "{error}");
    }
}
