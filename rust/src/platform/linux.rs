//! What Linux needs that is neither X11 nor Wayland: a leash for a child
//! Cadent did not write, the single-instance lock and the socket a second
//! launch knocks on, run at login, the core count, desktop notifications,
//! and the signals the bench drives a run with.
//!
//! The names are a prototype's own. The lock is `cadent-rs.lock`, the socket
//! `cadent-rs.sock` and the login entry
//! `<desktop id>.desktop` (`com.mikeallisonjs.cadent.rs-prototype.desktop` for a build given no id), where today's app has
//! `cadent.lock`, `cadent.sock` and `com.mikeallisonjs.cadent.desktop`, so
//! the two neither shut each other out, answer each other's knock, nor
//! overwrite each other's entry.

use super::{Asked, Autostart};
use futures_util::StreamExt;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

pub const LOCK_NAME: &str = "cadent-rs.lock";
pub const SOCKET_NAME: &str = "cadent-rs.sock";
const KNOCK: &[u8] = b"settings\n";
const KNOCK_WAIT: Duration = Duration::from_secs(1);
const TOKEN_NAME: &str = "cadent-rs.activation";
const TOKEN_MAX: usize = 256;
const TOKEN_FRESH: Duration = Duration::from_secs(10);
const TODAYS_APP_ID: &str = "com.mikeallisonjs.cadent";
const UNNAMED_BUILD_ENTRY: &str = "com.mikeallisonjs.cadent.rs-prototype.desktop";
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

fn socket_path() -> PathBuf {
    crate::config::data_dir().join(SOCKET_NAME)
}

/// Ask the Cadent that holds the lock to show its settings window, which is
/// what lets a desktop with no tray reach Settings by starting Cadent again.
/// False when nothing answered.
pub fn raise_running() -> bool {
    knock(&socket_path())
}

fn knock(socket: &Path) -> bool {
    let said = knock_text(std::env::var("XDG_ACTIVATION_TOKEN").ok().as_deref());
    UnixStream::connect(socket)
        .and_then(|mut stream| {
            stream.set_write_timeout(Some(KNOCK_WAIT))?;
            stream.write_all(said.as_bytes())
        })
        .is_ok()
}

/// What a second launch says: the word, and after it the activation token
/// its launcher gave it, when it was given one. The token is the user's
/// leave for a window to come to the front, and only the launch has it.
fn knock_text(token: Option<&str>) -> String {
    match token.filter(|t| !t.is_empty() && t.len() <= TOKEN_MAX && t.chars().all(|c| c.is_ascii_graphic())) {
        Some(token) => format!("settings {token}\n"),
        None => String::from_utf8_lossy(KNOCK).into_owned(),
    }
}

/// Whether what arrived on the socket is a knock, and the token in it.
fn heard_knock(said: &[u8]) -> Option<Option<String>> {
    let said = std::str::from_utf8(said).ok()?.strip_suffix('\n')?;
    match said.split_once(' ') {
        None if said == "settings" => Some(None),
        Some(("settings", token)) if !token.is_empty() && token.chars().all(|c| c.is_ascii_graphic()) => {
            Some(Some(token.to_string()))
        }
        _ => None,
    }
}

fn token_path() -> PathBuf {
    crate::config::data_dir().join(TOKEN_NAME)
}

/// The activation token the last second launch brought, once, and only
/// while it is fresh: a compositor honours one for a few seconds.
pub fn take_activation_token() -> Option<String> {
    let path = token_path();
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age < TOKEN_FRESH);
    let token = std::fs::read_to_string(&path).ok();
    let _ = std::fs::remove_file(&path);
    token.filter(|t| fresh && !t.is_empty())
}

type Hearer = Box<dyn Fn(Asked) + Send + Sync>;

/// Whoever hears what this process is asked for from outside its loop.
static HEARER: OnceLock<Hearer> = OnceLock::new();

/// Hear a second launch's knock, the tray's "About Cadent…" and a click on
/// a notification. Only the holder of the lock calls this, so a socket file
/// already there is a dead Cadent's and is replaced.
pub fn on_asked(heard: impl Fn(Asked) + Send + Sync + 'static) {
    if HEARER.set(Box::new(heard)).is_ok() {
        listen(&socket_path(), || ask(Asked::Settings));
    }
}

/// Pass an ask on to the loop. Nothing hears it before `on_asked`.
pub fn ask(what: Asked) {
    if let Some(heard) = HEARER.get() {
        heard(what);
    }
}

fn listen(socket: &Path, asked: impl Fn() + Send + 'static) -> bool {
    let _ = std::fs::remove_file(socket);
    let listener = match UnixListener::bind(socket) {
        Ok(listener) => listener,
        Err(e) => {
            crate::warn!("cannot listen for a second launch: {e}");
            return false;
        }
    };
    std::thread::Builder::new()
        .name("cadent-second-launch".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    return;
                };
                let _ = stream.set_read_timeout(Some(KNOCK_WAIT));
                let mut said = Vec::new();
                let _ = stream
                    .take((KNOCK.len() + 1 + TOKEN_MAX) as u64)
                    .read_to_end(&mut said);
                if let Some(token) = heard_knock(&said) {
                    let _ = std::fs::remove_file(token_path());
                    if let Some(token) = token {
                        let _ = std::fs::write(token_path(), token);
                    }
                    asked();
                }
            }
        })
        .is_ok()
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

/// The login entry's file name for a desktop id: the id's own, as today's
/// app has it. A build given no identity goes by today's id, and keeps a
/// name of its own there so that it can never overwrite today's entry.
pub fn entry_name(app_id: &str) -> String {
    if app_id == TODAYS_APP_ID {
        UNNAMED_BUILD_ENTRY.to_string()
    } else {
        format!("{app_id}.desktop")
    }
}

/// The entry for `executable`, under this build's own name and icon. A copy
/// started on a data directory of its own names it, because a login sets no
/// variables.
pub fn entry_text(executable: &str, data_dir: Option<&str>) -> String {
    let (name, icon) = (LAUNCHER_NAME, super::portal::APP_ID);
    let mut exec = quoted(executable);
    if let Some(dir) = data_dir.filter(|d| !d.is_empty()) {
        exec.push_str(" --data-dir ");
        exec.push_str(&quoted(dir));
    }
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\nTryExec={executable}\nIcon={icon}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// What a launcher calls this build. A packaged preview is built with
/// `CADENT_APP_NAME` set, beside its `CADENT_APP_ID`.
pub const LAUNCHER_NAME: &str = match option_env!("CADENT_APP_NAME") {
    Some(name) => name,
    None => "Cadent",
};
const ICONS: [(u32, &[u8]); 3] = [
    (48, include_bytes!("../../../packaging/icons/png/cadent-48.png")),
    (128, include_bytes!("../../../packaging/icons/png/cadent-128.png")),
    (256, include_bytes!("../../../packaging/icons/png/cadent-256.png")),
];

/// The launcher entry for `executable` (ADR 0009, ADR 0011). The one id is
/// the file's name, `Icon=` and `StartupWMClass=`. The last line is what
/// makes KWin offer this executable its window-management protocol, which
/// is how Cadent learns the focused app on Plasma; KWin finds the entry by
/// the path in `Exec=`.
pub fn launcher_text(executable: &str, app_id: &str, name: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nComment=Local push-to-talk dictation\nExec={}\nIcon={app_id}\nTerminal=false\nCategories=Utility;AudioVideo;\nStartupWMClass={app_id}\nX-KDE-Wayland-Interfaces=org_kde_plasma_window_management\n",
        quoted(executable)
    )
}

/// The path a launcher or a login should start: the AppImage's own file
/// where there is one, because inside an AppImage the executable is at a
/// mount point that is gone when the process is.
pub fn launch_path(appimage: Option<&str>, executable: &str) -> String {
    match appimage.filter(|path| !path.is_empty()) {
        Some(path) => std::path::absolute(path)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| path.to_string()),
        None => executable.to_string(),
    }
}

fn this_launch_path() -> String {
    let executable = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    launch_path(std::env::var("APPIMAGE").ok().as_deref(), &executable)
}

fn data_home(env: &super::desktop_files::Env) -> PathBuf {
    match env.get("XDG_DATA_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env.get("HOME").map(String::as_str).unwrap_or("")).join(".local/share"),
    }
}

/// A desktop file of this id in a system-wide directory: a package manager
/// put it there, and it stays the one that counts.
fn system_entry_exists(env: &super::desktop_files::Env, app_id: &str) -> bool {
    let home = data_home(env);
    env.get("XDG_DATA_DIRS")
        .map(String::as_str)
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or("/usr/local/share:/usr/share")
        .split(':')
        .filter(|dir| !dir.is_empty() && Path::new(dir) != home)
        .any(|dir| {
            Path::new(dir)
                .join("applications")
                .join(format!("{app_id}.desktop"))
                .is_file()
        })
}

/// A tarball and an AppImage have no install step, so on its first run
/// Cadent writes its own launcher entry and icons under `$XDG_DATA_HOME`,
/// and leaves both alone where a package installed an entry system-wide
/// (ADR 0011). Returns whether anything was written.
pub fn write_launcher(env: &super::desktop_files::Env, app_id: &str, name: &str, executable: &str) -> bool {
    if system_entry_exists(env, app_id) {
        return false;
    }
    let home = data_home(env);
    let entry = home.join("applications").join(format!("{app_id}.desktop"));
    let text = launcher_text(executable, app_id, name);
    let mut wrote = false;
    if std::fs::read_to_string(&entry).ok().as_deref() != Some(text.as_str()) {
        let written = entry
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&entry, &text));
        match written {
            Ok(()) => wrote = true,
            Err(e) => crate::warn!("could not write the launcher entry: {e}"),
        }
    }
    for (size, png) in ICONS {
        let icon = home
            .join(format!("icons/hicolor/{size}x{size}/apps"))
            .join(format!("{app_id}.png"));
        if !icon.is_file() {
            let _ = icon
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&icon, png));
            wrote = true;
        }
    }
    wrote
}

/// Write this build's launcher entry, where the build has an identity of
/// its own. One that goes by today's id writes nothing: today's Cadent
/// keeps that entry pointed at itself, and the two would take turns.
pub fn ensure_launcher() {
    use super::portal::{APP_ID, TODAYS_APP_ID};
    if APP_ID == TODAYS_APP_ID {
        return;
    }
    let env: super::desktop_files::Env = std::env::vars().collect();
    if write_launcher(&env, APP_ID, LAUNCHER_NAME, &this_launch_path()) {
        crate::info!("launcher: wrote the entry for {APP_ID}");
    }
}

/// Start at login through an XDG autostart entry (ADR 0011). `TryExec=` is
/// what makes a deleted or moved copy disable itself at login.
pub struct XdgAutostart {
    path: PathBuf,
    text: String,
}

impl XdgAutostart {
    pub fn for_this_app() -> XdgAutostart {
        let executable = this_launch_path();
        let data_dir = std::env::var("CADENT_DATA_DIR").ok();
        XdgAutostart::at(config_home().join("autostart"), &executable, data_dir.as_deref())
    }

    pub fn at(dir: PathBuf, executable: &str, data_dir: Option<&str>) -> XdgAutostart {
        XdgAutostart {
            path: dir.join(entry_name(super::portal::APP_ID)),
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

/// What became of a microphone today's Cadent had chosen.
#[derive(Debug, PartialEq, Eq)]
pub enum Microphone {
    /// This app lists it under the same name.
    Same,
    /// It is this one here.
    Named(String),
    /// A device that is not connected now, under the name this app will
    /// list it by when it is.
    Away(String),
    /// It is not one this app can name, for this reason.
    Default(&'static str),
}

/// A microphone as today's Cadent stored it, found among `here`, the names
/// this app lists. Today's names are PortAudio's: a hardware device is
/// `<card>: <device> (hw:C,D)`, and an ALSA plugin goes by its short name.
/// This app's are ALSA's descriptions: `<card>, <device>`, and a sentence
/// for a plugin. A hardware device's name here follows from today's alone,
/// so one that is not connected keeps its place under the name it will
/// have when it is. `default`, `sysdefault`, `pipewire` and `pulse` are
/// whatever the system is using, which is the default; a converter plugin
/// is no microphone.
pub fn todays_microphone_here(todays: &str, here: &[String]) -> Microphone {
    if here.iter().any(|name| name == todays) {
        return Microphone::Same;
    }
    if matches!(todays, "default" | "sysdefault" | "pipewire" | "pulse") {
        return Microphone::Default("is whatever the system is using");
    }
    if todays == "jack" {
        let described = "JACK Audio Connection Kit";
        return match here.iter().find(|name| name.as_str() == described) {
            Some(name) => Microphone::Named(name.clone()),
            None => Microphone::Default("isn't offered here"),
        };
    }
    let hardware = todays
        .rsplit_once(" (hw:")
        .filter(|(_, address)| address.ends_with(')'))
        .and_then(|(named, _)| named.split_once(": "));
    match hardware {
        Some((card, device)) => {
            let described = format!("{card}, {device}");
            if here.contains(&described) {
                Microphone::Named(described)
            } else {
                Microphone::Away(described)
            }
        }
        None => Microphone::Default("isn't one this app lists"),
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

const DESKTOP_NAMES: [(&str, &str); 12] = [
    ("kde", "KDE Plasma"),
    ("gnome", "GNOME"),
    ("sway", "Sway"),
    ("hyprland", "Hyprland"),
    ("xfce", "Xfce"),
    ("x-cinnamon", "Cinnamon"),
    ("cinnamon", "Cinnamon"),
    ("mate", "MATE"),
    ("lxqt", "LXQt"),
    ("budgie", "Budgie"),
    ("cosmic", "COSMIC"),
    ("pantheon", "Pantheon"),
];

/// The desktop's name from `XDG_CURRENT_DESKTOP`: the first of its parts
/// that is one Cadent names.
pub fn desktop_name(current_desktop: &str) -> Option<&'static str> {
    current_desktop
        .split(':')
        .map(|part| part.trim().to_lowercase())
        .find_map(|part| {
            DESKTOP_NAMES
                .iter()
                .find(|(token, _)| *token == part)
                .map(|(_, name)| *name)
        })
}

const TRAY_WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Whether a tray host is showing icons: a StatusNotifierWatcher that says
/// a host has registered with it, which is what today's app asks through
/// Qt. Asked each time a window opens, since a panel can start after Cadent
/// and can go away.
pub fn tray_host_present() -> bool {
    zbus::block_on(async {
        let bus = zbus::Connection::session().await.ok()?;
        let reply = bus
            .call_method(
                Some(TRAY_WATCHER),
                "/StatusNotifierWatcher",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(TRAY_WATCHER, "IsStatusNotifierHostRegistered"),
            )
            .await
            .ok()?;
        let value: zbus::OwnedVariant = reply.body().deserialize().ok()?;
        let mut inner: zbus::Variant = value.into();
        while let zbus::Variant::Variant(boxed) = inner {
            inner = *boxed;
        }
        Some(matches!(inner, zbus::Variant::Bool(true)))
    })
    .unwrap_or(false)
}

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
/// The action a click on a notification's body invokes, by the
/// notification specification. A service may show its label or not.
const DEFAULT_ACTION: &str = "default";
/// How long a notification is waited on for a click. A service that keeps
/// notifications in a list may never say one was closed.
const NOTICE_WAIT: Duration = Duration::from_secs(600);

/// What a signal of the notification service says about notification `id`:
/// `Some(true)` for a click on it, `Some(false)` when it has gone, `None`
/// for anything else.
fn notice_outcome(member: &str, id: u32, of: u32, action: Option<&str>) -> Option<bool> {
    if of != id {
        return None;
    }
    match (member, action) {
        ("ActionInvoked", Some(DEFAULT_ACTION)) => Some(true),
        ("NotificationClosed", _) => Some(false),
        _ => None,
    }
}

/// A desktop notification, which is where today's tray messages go on Linux
/// (ADR 0014): the tray's host shows none of its own. Sent from a thread of
/// its own on a connection of its own, so a desktop with no notification
/// service costs the caller nothing. The thread then waits for a click on
/// it, which the loop hears as `Asked::Notice`, until the notification goes
/// or ten minutes pass. With `CADENT_NO_TOASTS` set the words go to the log
/// only.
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
            let clicked = zbus::block_on(async {
                let bus = zbus::Connection::session().await?;
                let rule = zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .interface(NOTIFICATIONS)
                    .path(NOTIFICATIONS_PATH)
                    .build()?;
                let mut signals = zbus::MessageStream::for_match_rule(rule, &bus, None).await?;
                let mut hints: std::collections::HashMap<&str, zbus::Variant> =
                    std::collections::HashMap::new();
                let app_id = super::portal::app_id();
                hints.insert("desktop-entry", zbus::Variant::from(app_id.as_str()));
                hints.insert("urgency", zbus::Variant::from(if urgent { 2u8 } else { 1u8 }));
                let reply = bus
                    .call_method(
                        Some(NOTIFICATIONS),
                        NOTIFICATIONS_PATH,
                        Some(NOTIFICATIONS),
                        "Notify",
                        &(
                            "Cadent",
                            0u32,
                            app_id.as_str(),
                            title.as_str(),
                            body.as_str(),
                            vec![DEFAULT_ACTION, "Open"],
                            hints,
                            -1i32,
                        ),
                    )
                    .await?;
                let id: u32 = reply.body().deserialize()?;
                let closer = bus.clone();
                let _ = std::thread::Builder::new()
                    .name("cadent-notify-wait".into())
                    .spawn(move || {
                        std::thread::sleep(NOTICE_WAIT);
                        let _ = zbus::block_on(closer.close());
                    });
                while let Some(Ok(signal)) = signals.next().await {
                    let header = signal.header();
                    let member = header
                        .member()
                        .map(|member| member.to_string())
                        .unwrap_or_default();
                    drop(header);
                    let body = signal.body();
                    let (of, action) = match body.deserialize::<(u32, String)>() {
                        Ok((of, action)) => (of, Some(action)),
                        Err(_) => (
                            body.deserialize::<(u32, u32)>().map(|(of, _)| of).unwrap_or(0),
                            None,
                        ),
                    };
                    if let Some(clicked) = notice_outcome(&member, id, of, action.as_deref()) {
                        return Ok::<bool, zbus::Error>(clicked);
                    }
                }
                Ok(false)
            });
            match clicked {
                Ok(true) => ask(Asked::Notice),
                Ok(false) => {}
                Err(e) => crate::info!("no desktop notification: {e}"),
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
        assert!(plain.contains(&format!("\nName={LAUNCHER_NAME}\n")));
        assert!(plain.contains(&format!("\nIcon={}\n", crate::platform::portal::APP_ID)));
        let scratch = entry_text("/home/me/my apps/cadent", Some("/home/me/try $1"));
        assert!(scratch.contains("\nExec=\"/home/me/my apps/cadent\" --data-dir \"/home/me/try \\$1\"\n"));
        assert!(scratch.contains("\nTryExec=/home/me/my apps/cadent\n"));
    }

    #[test]
    fn the_launcher_entry_carries_one_id_and_asks_kwin_for_the_window_list() {
        let text = launcher_text(
            "/opt/cadent rs/cadent-rs",
            "org.example.cadent-rs",
            "Cadent (Rust preview)",
        );
        for line in [
            "[Desktop Entry]",
            "Name=Cadent (Rust preview)",
            "Exec=\"/opt/cadent rs/cadent-rs\"",
            "Icon=org.example.cadent-rs",
            "StartupWMClass=org.example.cadent-rs",
            "X-KDE-Wayland-Interfaces=org_kde_plasma_window_management",
        ] {
            assert!(text.lines().any(|found| found == line), "{line}\n{text}");
        }
    }

    #[test]
    fn an_appimage_is_started_by_its_own_file_and_anything_else_by_its_executable() {
        assert_eq!(
            launch_path(Some("/home/me/Cadent.AppImage"), "/tmp/.mount_x/usr/bin/cadent"),
            "/home/me/Cadent.AppImage"
        );
        assert_eq!(launch_path(None, "/opt/cadent/cadent"), "/opt/cadent/cadent");
        assert_eq!(launch_path(Some(""), "/opt/cadent/cadent"), "/opt/cadent/cadent");
    }

    #[test]
    fn the_first_run_writes_a_launcher_once_and_never_over_a_packages() {
        let root = std::env::temp_dir().join(format!("cadent-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (home, system) = (root.join("home"), root.join("system"));
        let env: super::super::desktop_files::Env = [
            ("XDG_DATA_HOME", home.to_string_lossy().into_owned()),
            ("XDG_DATA_DIRS", system.to_string_lossy().into_owned()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        let id = "org.example.cadent-rs";
        let entry = home.join("applications").join(format!("{id}.desktop"));
        assert!(write_launcher(&env, id, "Cadent", "/opt/a/cadent"));
        assert!(std::fs::read_to_string(&entry)
            .unwrap()
            .contains("\nExec=/opt/a/cadent\n"));
        for size in [48, 128, 256] {
            assert!(home
                .join(format!("icons/hicolor/{size}x{size}/apps/{id}.png"))
                .is_file());
        }
        assert!(!write_launcher(&env, id, "Cadent", "/opt/a/cadent"));
        assert!(write_launcher(&env, id, "Cadent", "/opt/b/cadent"));
        assert!(std::fs::read_to_string(&entry)
            .unwrap()
            .contains("\nExec=/opt/b/cadent\n"));
        std::fs::remove_file(&entry).unwrap();
        std::fs::create_dir_all(system.join("applications")).unwrap();
        std::fs::write(system.join("applications").join(format!("{id}.desktop")), "").unwrap();
        assert!(!write_launcher(&env, id, "Cadent", "/opt/a/cadent"));
        assert!(!entry.exists());
        let _ = std::fs::remove_dir_all(&root);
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
        assert!(
            std::fs::read_to_string(dir.join(entry_name(crate::platform::portal::APP_ID)))
                .unwrap()
                .contains("Exec=/elsewhere/cadent\n")
        );
        moved.set_enabled(false).unwrap();
        moved.set_enabled(false).unwrap();
        assert!(!entry.is_enabled());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_knock_carries_the_launchers_token_and_nothing_else() {
        assert_eq!(knock_text(None), "settings\n");
        assert_eq!(knock_text(Some("")), "settings\n");
        assert_eq!(knock_text(Some("two words")), "settings\n");
        assert_eq!(knock_text(Some("kwin-1")), "settings kwin-1\n");
        assert_eq!(heard_knock(b"settings\n"), Some(None));
        assert_eq!(
            heard_knock(b"settings kwin-1\n"),
            Some(Some("kwin-1".to_string()))
        );
        assert_eq!(heard_knock(b"settings"), None);
        assert_eq!(heard_knock(b"settings \n"), None);
        assert_eq!(heard_knock(b"quit\n"), None);
    }

    #[test]
    fn a_microphone_today_named_is_found_under_this_apps_name_for_it() {
        let here: Vec<String> = [
            "Default ALSA Output (currently PipeWire Media Server)",
            "HDA Intel PCH, ALC898 Analog",
            "PipeWire Sound Server",
            "PulseAudio Sound Server",
            "Rate Converter Plugin Using Speex Resampler",
        ]
        .map(String::from)
        .to_vec();
        let found = |name: &str| todays_microphone_here(name, &here);
        assert_eq!(
            found("HDA Intel PCH: ALC898 Analog (hw:0,0)"),
            Microphone::Named("HDA Intel PCH, ALC898 Analog".into())
        );
        assert_eq!(found("PipeWire Sound Server"), Microphone::Same);
        for system in ["default", "sysdefault", "pipewire", "pulse"] {
            assert_eq!(
                found(system),
                Microphone::Default("is whatever the system is using"),
                "{system}"
            );
        }
        assert_eq!(
            found("Blue Yeti: USB Audio (hw:2,0)"),
            Microphone::Away("Blue Yeti, USB Audio".into())
        );
        assert_eq!(
            found("Jabra: Evolve 65: USB Audio (hw:1,0)"),
            Microphone::Away("Jabra, Evolve 65: USB Audio".into())
        );
        assert_eq!(found("jack"), Microphone::Default("isn't offered here"));
        for unnamed in ["speexrate", "my-own-pcm", "Blue Yeti (hw:2"] {
            assert_eq!(
                found(unnamed),
                Microphone::Default("isn't one this app lists"),
                "{unnamed}"
            );
        }
    }

    #[test]
    fn the_entry_is_not_todays() {
        assert_ne!(entry_name(TODAYS_APP_ID), "com.mikeallisonjs.cadent.desktop");
        assert_eq!(
            entry_name("com.mikeallisonjs.cadent-rs"),
            "com.mikeallisonjs.cadent-rs.desktop"
        );
        assert_ne!(LOCK_NAME, "cadent.lock");
        assert_ne!(SOCKET_NAME, "cadent.sock");
    }

    #[test]
    fn the_desktop_is_named_from_the_first_part_cadent_knows() {
        assert_eq!(desktop_name("KDE"), Some("KDE Plasma"));
        assert_eq!(desktop_name("ubuntu:GNOME"), Some("GNOME"));
        assert_eq!(desktop_name("X-Cinnamon"), Some("Cinnamon"));
        assert_eq!(desktop_name("sway"), Some("Sway"));
        assert_eq!(desktop_name("something-else"), None);
        assert_eq!(desktop_name(""), None);
    }

    #[test]
    fn a_click_on_this_notification_is_heard_and_nothing_else_is() {
        assert_eq!(notice_outcome("ActionInvoked", 7, 7, Some("default")), Some(true));
        assert_eq!(notice_outcome("ActionInvoked", 7, 8, Some("default")), None);
        assert_eq!(notice_outcome("ActionInvoked", 7, 7, Some("dismiss")), None);
        assert_eq!(notice_outcome("NotificationClosed", 7, 7, None), Some(false));
        assert_eq!(notice_outcome("NotificationClosed", 7, 9, None), None);
        assert_eq!(notice_outcome("ActivationToken", 7, 7, Some("token")), None);
    }

    #[test]
    fn a_second_launch_knocks_and_the_first_hears_only_that() {
        let dir = std::env::temp_dir().join(format!("cadent-knock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join(SOCKET_NAME);
        assert!(!knock(&socket), "nobody is listening yet");
        std::fs::write(&socket, "left by a Cadent that died").unwrap();
        let (heard, hearing) = std::sync::mpsc::channel();
        assert!(listen(&socket, move || {
            let _ = heard.send(());
        }));
        let mut stranger = UnixStream::connect(&socket).unwrap();
        stranger.write_all(b"quit\n").unwrap();
        drop(stranger);
        assert!(knock(&socket));
        assert!(hearing.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(hearing.recv_timeout(Duration::from_millis(200)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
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
