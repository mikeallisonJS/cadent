//! What Linux needs that is neither X11 nor Wayland: a leash for a child
//! Cadent did not write, the single-instance lock, run at login, the core
//! count, desktop notifications, and the signals the bench drives a run with.
//!
//! The names are a prototype's own. The lock is `cadent-rs.lock` and the
//! login entry `com.mikeallisonjs.cadent.rs-prototype.desktop`, where today's
//! app has `cadent.lock` and `com.mikeallisonjs.cadent.desktop`, so the two
//! neither shut each other out nor overwrite each other's entry.

use super::Autostart;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

pub const LOCK_NAME: &str = "cadent-rs.lock";
pub const ENTRY_NAME: &str = "com.mikeallisonjs.cadent.rs-prototype.desktop";
const ENTRY_TITLE: &str = "Cadent (Rust prototype)";
const LEASH: &str = "leash";

/// Holds a child to this process's life. A helper process waits on a pipe
/// only this process holds the other end of; when the pipe closes, however
/// this process ended, the helper kills the child. Dropping the leash closes
/// the pipe.
///
/// The kernel's own parent-death signal is not used, because it fires when
/// the thread that started the child ends, and the cleanup server is started
/// from a thread that does.
struct Leash {
    helper: Child,
}

impl Drop for Leash {
    fn drop(&mut self) {
        drop(self.helper.stdin.take());
        let _ = self.helper.wait();
    }
}

pub fn adopt_child(child: &Child) -> Option<Box<dyn std::any::Any + Send>> {
    let exe = std::env::current_exe().ok()?;
    let helper = Command::new(exe)
        .args([LEASH, &child.id().to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| crate::warn!("could not leash child {}: {e}", child.id()))
        .ok()?;
    Some(Box::new(Leash { helper }))
}

/// `cadent leash <pid>`: wait until standard input closes, then kill `pid`.
/// Leaves quietly if `pid` ends first. The child is held by a pidfd, so a
/// recycled process id is never the one killed.
pub fn leash(pid: i32) -> i32 {
    leash_on(0, pid)
}

fn leash_on(pipe: i32, pid: i32) -> i32 {
    unsafe {
        let child = libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32;
        if child < 0 {
            return 1;
        }
        loop {
            let mut fds = [
                libc::pollfd {
                    fd: pipe,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: child,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            if libc::poll(fds.as_mut_ptr(), 2, -1) < 0 {
                continue;
            }
            if fds[1].revents != 0 {
                return 0;
            }
            if fds[0].revents != 0 {
                let mut byte = [0u8; 64];
                if libc::read(pipe, byte.as_mut_ptr().cast(), byte.len()) <= 0 {
                    libc::syscall(
                        libc::SYS_pidfd_send_signal,
                        child,
                        libc::SIGKILL,
                        std::ptr::null::<libc::siginfo_t>(),
                        0,
                    );
                    return 0;
                }
            }
        }
    }
}

/// Whether this is the only prototype running on this data directory. The
/// lock is the kernel's and goes when the process does, however it ends.
pub fn claim_single_instance() -> bool {
    let path = crate::config::data_dir().join(LOCK_NAME);
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
    else {
        return true;
    };
    let claimed = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if claimed {
        std::mem::forget(file);
    }
    claimed
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
}

/// A path as one `Exec=` argument: desktop entries expand no variables, and
/// a space or reserved character needs double quotes.
pub fn quoted(path: &str) -> String {
    let path = path.replace('%', "%%");
    if !path.chars().any(|c| " \t\n\"'\\><~|&;$*?#()`".contains(c)) {
        return path;
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        if "\"`$\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// The entry for `executable`. A copy started on a data directory of its own
/// names it, because a login sets no variables.
pub fn entry_text(executable: &str, data_dir: Option<&str>) -> String {
    let mut exec = quoted(executable);
    if let Some(dir) = data_dir.filter(|d| !d.is_empty()) {
        exec.push_str(" --data-dir ");
        exec.push_str(&quoted(dir));
    }
    format!(
        "[Desktop Entry]\nType=Application\nName={ENTRY_TITLE}\nExec={exec}\nTryExec={executable}\nIcon=com.mikeallisonjs.cadent\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// Start at login through an XDG autostart entry (ADR 0011). `TryExec=` is
/// what makes a deleted or moved copy disable itself at login.
pub struct XdgAutostart {
    path: PathBuf,
    text: String,
}

impl XdgAutostart {
    pub fn for_this_app() -> XdgAutostart {
        let executable = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let data_dir = std::env::var("CADENT_DATA_DIR").ok();
        XdgAutostart::at(config_home().join("autostart"), &executable, data_dir.as_deref())
    }

    pub fn at(dir: PathBuf, executable: &str, data_dir: Option<&str>) -> XdgAutostart {
        XdgAutostart {
            path: dir.join(ENTRY_NAME),
            text: entry_text(executable, data_dir),
        }
    }
}

impl Autostart for XdgAutostart {
    /// Whether the entry exists. One that names another executable or data
    /// directory is rewritten: the tick said on, so it stays on and points at
    /// what is running.
    fn is_enabled(&self) -> bool {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                if text != self.text {
                    let _ = std::fs::write(&self.path, &self.text);
                }
                true
            }
            Err(_) => false,
        }
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        let outcome = if enabled {
            self.path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::File::create(&self.path))
                .and_then(|mut file| file.write_all(self.text.as_bytes()))
        } else {
            match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        };
        outcome.map_err(|e| format!("Couldn't change the login entry: {e}"))
    }

    fn label(&self) -> &'static str {
        "Start at login"
    }
}

/// Physical cores, as `/proc/cpuinfo` pairs packages with core ids.
pub fn physical_cores() -> Option<usize> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let mut cores = std::collections::HashSet::new();
    let (mut package, mut core) = (None, None);
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if let (Some(p), Some(c)) = (package.take(), core.take()) {
                cores.insert((p, c));
            }
            continue;
        }
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        match key.trim() {
            "physical id" => package = value.trim().parse::<u32>().ok(),
            "core id" => core = value.trim().parse::<u32>().ok(),
            _ => {}
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

/// A desktop notification, which is where today's tray messages go on Linux
/// (ADR 0014): the tray's host shows none of its own. Sent from a thread of
/// its own on a connection of its own, so a desktop with no notification
/// service costs the caller nothing. With `CADENT_NO_TOASTS` set the words
/// go to the log only.
pub fn notify(title: &str, body: &str, urgent: bool) {
    crate::info!(
        "notice ({}): {title}: {body}",
        if urgent { "Warning" } else { "Information" }
    );
    if std::env::var_os("CADENT_NO_TOASTS").is_some() {
        return;
    }
    let (title, body) = (title.to_string(), body.to_string());
    let _ = std::thread::Builder::new()
        .name("cadent-notify".into())
        .spawn(move || {
            let sent = zbus::block_on(async {
                let bus = zbus::Connection::session().await?;
                let mut hints: std::collections::HashMap<&str, zbus::Variant> =
                    std::collections::HashMap::new();
                hints.insert("desktop-entry", zbus::Variant::from(super::portal::APP_ID));
                hints.insert("urgency", zbus::Variant::from(if urgent { 2u8 } else { 1u8 }));
                bus.call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "Notify",
                    &(
                        "Cadent",
                        0u32,
                        super::portal::APP_ID,
                        title.as_str(),
                        body.as_str(),
                        Vec::<&str>::new(),
                        hints,
                        -1i32,
                    ),
                )
                .await
            });
            if let Err(e) = sent {
                crate::info!("no desktop notification: {e}");
            }
        });
}

/// `cadent signal <pid> down|up|quit|pause|cleanup|autostart`: the signals
/// the resident loop takes for the hotkey and the tray's menu while
/// `CADENT_TEST_SIGNALS` is set. `quit` always works.
pub fn raise(pid: i32, name: &str) -> i32 {
    let signal = match name {
        "down" => Some(libc::SIGUSR1),
        "up" => Some(libc::SIGUSR2),
        "quit" => Some(libc::SIGTERM),
        "pause" => Some(libc::SIGURG),
        "cleanup" => Some(libc::SIGWINCH),
        "autostart" => Some(libc::SIGIO),
        _ => None,
    };
    match signal {
        Some(signal) if pid > 0 && unsafe { libc::kill(pid, signal) } == 0 => 0,
        Some(_) => 1,
        None => {
            eprintln!("cadent signal: unknown signal {name:?}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_entry_names_the_executable_and_its_data_directory() {
        let plain = entry_text("/opt/cadent/cadent", None);
        assert!(plain.contains("\nExec=/opt/cadent/cadent\n"));
        assert!(plain.contains("\nTryExec=/opt/cadent/cadent\n"));
        assert!(plain.contains("\nName=Cadent (Rust prototype)\n"));
        let scratch = entry_text("/home/me/my apps/cadent", Some("/home/me/try $1"));
        assert!(scratch.contains("\nExec=\"/home/me/my apps/cadent\" --data-dir \"/home/me/try \\$1\"\n"));
        assert!(scratch.contains("\nTryExec=/home/me/my apps/cadent\n"));
    }

    #[test]
    fn the_tick_writes_the_entry_and_takes_it_out_again() {
        let dir = std::env::temp_dir().join(format!("cadent-autostart-{}", std::process::id()));
        let entry = XdgAutostart::at(dir.clone(), "/opt/cadent/cadent", Some("/data"));
        assert!(!entry.is_enabled());
        entry.set_enabled(true).unwrap();
        assert!(entry.is_enabled());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let moved = XdgAutostart::at(dir.clone(), "/elsewhere/cadent", None);
        assert!(moved.is_enabled());
        assert!(std::fs::read_to_string(dir.join(ENTRY_NAME))
            .unwrap()
            .contains("Exec=/elsewhere/cadent\n"));
        moved.set_enabled(false).unwrap();
        moved.set_enabled(false).unwrap();
        assert!(!entry.is_enabled());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_entry_is_not_todays() {
        assert_ne!(ENTRY_NAME, "com.mikeallisonjs.cadent.desktop");
        assert_ne!(LOCK_NAME, "cadent.lock");
    }

    #[test]
    fn a_leash_kills_its_child_when_the_pipe_closes_and_leaves_when_the_child_does() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let (read, write) = {
            let mut fds = [0i32; 2];
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            (fds[0], fds[1])
        };
        let pid = child.id() as i32;
        let holder = std::thread::spawn(move || leash_on(read, pid));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(child.try_wait().unwrap().is_none());
        unsafe { libc::close(write) };
        assert_eq!(holder.join().unwrap(), 0);
        let status = child.wait().unwrap();
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(libc::SIGKILL)
        );
    }
}
