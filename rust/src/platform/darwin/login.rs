//! One Cadent at a time, and Cadent at login, under names of the prototype's
//! own so that an installed Cadent is neither shut out nor overwritten.
//!
//! The lock is `flock` on a file in the data directory, as today's adapter
//! has it: the kernel lets go when the process dies, so nothing goes stale.
//! Start at login is a LaunchAgent with `RunAtLoad` and no `KeepAlive`: a
//! crash is not answered by a relaunch that fights the lock.

use crate::platform::Autostart;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const AGENT_LABEL: &str = "com.mikeallisonjs.cadent-rs";
pub const LOCK_NAME: &str = "cadent-rs.lock";

/// The lock, kept for as long as the process lives.
static HELD: OnceLock<File> = OnceLock::new();

/// Try to be the one Cadent on this data directory. The winner's pid is
/// written into the lock file, for a second launch to find.
pub(crate) fn claim(lock: &Path) -> Option<File> {
    if let Some(dir) = lock.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock)
        .ok()?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return None;
    }
    let _ = file.set_len(0);
    let _ = write!(file, "{}", std::process::id());
    let _ = file.flush();
    Some(file)
}

/// The pid of whoever holds the lock, when somebody does.
pub(crate) fn holder(lock: &Path) -> Option<i32> {
    let mut file = File::options().read(true).write(true).open(lock).ok()?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return None;
    }
    let mut written = String::new();
    file.rewind().ok()?;
    file.read_to_string(&mut written).ok()?;
    written.trim().parse().ok().filter(|pid| *pid > 1)
}

fn lock_path() -> PathBuf {
    crate::config::data_dir().join(LOCK_NAME)
}

pub fn claim_single_instance() -> bool {
    if HELD.get().is_some() {
        return true;
    }
    match claim(&lock_path()) {
        Some(file) => HELD.set(file).is_ok(),
        None => false,
    }
}

/// The signal a second launch sends the first. macOS ignores it unless a
/// process asks for it, so nothing else sends it by accident.
pub const SHOW_SIGNAL: libc::c_int = libc::SIGINFO;

/// The signal the status item's "About Cadent…" sends its own process, for
/// the loop to open the About page. macOS's alone, and unused by anything
/// else here.
pub const ABOUT_SIGNAL: libc::c_int = libc::SIGEMT;

/// Ask the Cadent that holds the lock to show its settings window.
pub fn raise_running() -> bool {
    match holder(&lock_path()) {
        Some(pid) => unsafe { libc::kill(pid, SHOW_SIGNAL) == 0 },
        None => false,
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The LaunchAgent's property list: a label, what to run, and `RunAtLoad`.
pub(crate) fn agent_plist(label: &str, arguments: &[String]) -> String {
    let arguments: String = arguments
        .iter()
        .map(|argument| format!("\t\t<string>{}</string>\n", escaped(argument)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n{arguments}\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n</dict>\n</plist>\n",
        escaped(label)
    )
}

pub struct LaunchAgent {
    agents_dir: PathBuf,
    label: String,
    arguments: Vec<String>,
}

impl LaunchAgent {
    /// This executable on this data directory. `CADENT_LAUNCH_AGENTS_DIR`
    /// moves the agent out of `~/Library/LaunchAgents`, for a test that must
    /// leave nothing to run at the next login.
    pub fn for_this_app() -> LaunchAgent {
        let agents_dir = std::env::var_os("CADENT_LAUNCH_AGENTS_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/LaunchAgents")
            });
        let executable = std::env::current_exe().unwrap_or_default();
        LaunchAgent::at(
            agents_dir,
            AGENT_LABEL,
            vec![
                executable.to_string_lossy().into_owned(),
                "--data-dir".into(),
                crate::config::data_dir().to_string_lossy().into_owned(),
            ],
        )
    }

    pub fn at(agents_dir: PathBuf, label: &str, arguments: Vec<String>) -> LaunchAgent {
        LaunchAgent {
            agents_dir,
            label: label.to_string(),
            arguments,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.agents_dir.join(format!("{}.plist", self.label))
    }
}

impl Autostart for LaunchAgent {
    fn is_enabled(&self) -> bool {
        self.path().exists()
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        if enabled {
            std::fs::create_dir_all(&self.agents_dir).map_err(|e| e.to_string())?;
            std::fs::write(self.path(), agent_plist(&self.label, &self.arguments)).map_err(|e| e.to_string())
        } else {
            match std::fs::remove_file(self.path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        }
    }

    fn label(&self) -> &'static str {
        "Start at login"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-rs-test-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn enabling_writes_the_agent_and_disabling_removes_it() {
        let dir = scratch("agent").join("Library/LaunchAgents");
        let agent = LaunchAgent::at(
            dir.clone(),
            "com.example.cadent-test",
            vec![
                "/Applications/A & B/cadent".into(),
                "--data-dir".into(),
                "/tmp/<d>".into(),
            ],
        );
        assert!(!agent.is_enabled());
        agent.set_enabled(false).unwrap();
        agent.set_enabled(true).unwrap();
        assert!(agent.is_enabled());
        let written = std::fs::read_to_string(dir.join("com.example.cadent-test.plist")).unwrap();
        assert!(written.contains("<key>Label</key>\n\t<string>com.example.cadent-test</string>"));
        assert!(written.contains("<string>/Applications/A &amp; B/cadent</string>"));
        assert!(written.contains("<string>/tmp/&lt;d&gt;</string>"));
        assert!(written.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(!written.contains("KeepAlive"));
        let lint = std::process::Command::new("/usr/bin/plutil")
            .arg("-lint")
            .arg(agent.path())
            .output()
            .unwrap();
        assert!(lint.status.success(), "{}", String::from_utf8_lossy(&lint.stdout));
        agent.set_enabled(false).unwrap();
        assert!(!agent.is_enabled());
    }

    #[test]
    fn the_agent_is_the_prototypes_own_and_names_its_data_directory() {
        let agent = LaunchAgent::for_this_app();
        assert_eq!(
            agent.path().file_name().unwrap(),
            "com.mikeallisonjs.cadent-rs.plist"
        );
        assert_ne!(
            AGENT_LABEL, "com.mikeallisonjs.cadent",
            "today's app keeps its own agent"
        );
        assert_eq!(agent.arguments[1], "--data-dir");
        assert_eq!(agent.label(), "Start at login");
    }

    /// A test beside this one may be starting a process at the same moment,
    /// and for an instant that child holds a copy of every open file, the
    /// lock included. So "free again" is looked for over a second.
    #[test]
    fn the_second_claim_on_a_lock_is_refused_and_finds_the_first() {
        let lock = scratch("lock").join(LOCK_NAME);
        assert_eq!(holder(&lock), None);
        let first = claim(&lock).expect("the first claim wins");
        assert!(claim(&lock).is_none());
        assert_eq!(holder(&lock), Some(std::process::id() as i32));
        drop(first);
        let free_again = || {
            (0..100).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                holder(&lock).is_none()
            })
        };
        assert!(free_again(), "the lock goes with its holder");
        let regained = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            claim(&lock)
        });
        assert!(regained.is_some());
    }
}
