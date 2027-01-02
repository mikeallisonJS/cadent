//! The platform seam: the traits every OS fills, and the assembly per OS.
//!
//! On Linux the session type and desktop are read once at start and fix the
//! support tier (ADR 0007, ADR 0008). X11 is Whole: XRecord, XTEST and X
//! selections. Wayland is Portal, or Reduced on GNOME: the GlobalShortcuts
//! portal for the hotkey, and for paste whichever mechanism the compositor
//! offers. Windows is Whole: a low-level keyboard hook, `SendInput` and the
//! Win32 clipboard (ADR 0001). macOS is Whole too, with the ladder the other
//! way up: it pastes, and types only where an override says so (ADR 0001).
//!
//! Keys cross the seam as X keysyms on every OS. An adapter whose OS names
//! keys differently translates at its own edge.

#[cfg(target_os = "macos")]
pub mod darwin;
#[cfg(target_os = "linux")]
pub mod datacontrol;
#[cfg(target_os = "linux")]
pub mod desktop_files;
#[cfg(target_os = "linux")]
pub mod desktop_settings;
#[cfg(target_os = "linux")]
pub mod late_vulkan;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod live;
#[cfg(target_os = "linux")]
pub mod plasma_windows;
#[cfg(target_os = "linux")]
pub mod portal;
#[cfg(target_os = "linux")]
pub mod portal_input;
#[cfg(target_os = "linux")]
pub mod virtual_keyboard;
#[cfg(windows)]
pub mod win32;
#[cfg(target_os = "linux")]
pub mod x11;
#[cfg(target_os = "linux")]
pub mod x11_pill;

#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub trait Keyboard: Send + Sync {
    /// `Ok(false)` is a short send; `Err` is a failure the platform can detect.
    fn send_text(&self, text: &str) -> Result<bool, String>;
    fn send_chord(&self, keys: &[u32]) -> Result<(), String>;
    fn modifiers_down(&self) -> bool;
    /// Keep a held chord from opening a menu when it is let go. Only Windows
    /// needs it, for the Start menu. Called from the hotkey tap's own thread,
    /// so it must return at once.
    fn send_mask_key(&self) {}
}

pub trait Clipboard: Send + Sync {
    fn get_text(&self) -> Option<String>;
    fn set_text(&self, text: &str, exclude_from_history: bool) -> Result<(), String>;
    /// Moves whenever someone else writes the selection.
    fn sequence_number(&self) -> u64;
}

pub trait FocusedApp: Send + Sync {
    fn name(&self) -> String;
    fn permission_granted(&self) -> bool;
    /// Why input sent to the focused window would be silently dropped, where
    /// the OS can tell: an elevated window on Windows.
    fn injection_blocked(&self) -> Option<String> {
        None
    }
    /// What is running, as `(name, identity)`, for the "Add app" box of the
    /// settings window. The identity is what an override is keyed by.
    fn running_apps(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

pub type KeyEvent = Arc<dyn Fn(u32, bool, bool) + Send + Sync>;

pub trait HotkeyTap: Send + Sync {
    /// Start delivering `(keysym, down, injected)`. Returns at once.
    fn start(&self, combo: &str, on_event: KeyEvent) -> Result<(), String>;
    /// What the desktop says is bound, where the desktop owns the binding.
    fn binding(&self) -> Option<String>;
    fn request_permission(&self);
    /// A second chord this run listens for, under the name the desktop's own
    /// shortcut list gives it. Called before `start`. A tap that hears every
    /// key has nothing to do here, since its caller matches the chord.
    fn watch_also(&self, _id: &'static str, _description: &'static str, _combo: &str) {}
    /// Stop delivering keys, after which `start` may be called again.
    fn stop(&self) {}
    /// Listen for another chord without a restart. A tap that hears every
    /// key has nothing to do here, since its caller matches the chord; a tap
    /// whose binding the desktop owns asks the desktop again, or says why
    /// the chord stays as it was.
    fn rebind(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
}

pub trait Pill: Send + Sync {
    /// The least a pill can say: recording, working, or gone.
    fn show(&self, state: PillState);
    /// Everything today's pill says: the mode's glyph, a meter and a label.
    /// A pill that draws only the three states shows what it can of a frame
    /// and hides for the rest, which are labels it has no way to write.
    fn show_frame(&self, frame: &crate::pill::Frame) {
        self.show(match frame.state {
            crate::pill::State::Recording => PillState::Recording,
            crate::pill::State::Transcribing | crate::pill::State::Cleaning => PillState::Working,
            _ => PillState::Hidden,
        });
    }
    /// Where a level meter reads the microphone from.
    fn set_level(&self, _level: crate::audio::Level) {}
    /// Where the user put the pill, as fractions of the work area. `None` is
    /// the platform's own place for it.
    fn place(&self, _anchor: Option<(f64, f64)>) {}
    /// `system`, `light` or `dark`, as `config.json` has it.
    fn set_theme(&self, _theme: &str) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillState {
    Hidden,
    Recording,
    Working,
}

/// Run at login, where the platform has it.
pub trait Autostart: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn set_enabled(&self, enabled: bool) -> Result<(), String>;
    /// What the tray calls it.
    fn label(&self) -> &'static str;
}

pub fn autostart() -> Option<Box<dyn Autostart>> {
    #[cfg(windows)]
    return Some(Box::new(win32::autostart::RunKey::for_this_app()));
    #[cfg(target_os = "macos")]
    return Some(Box::new(darwin::login::LaunchAgent::for_this_app()));
    #[cfg(target_os = "linux")]
    return Some(Box::new(linux::XdgAutostart::for_this_app()));
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    None
}

/// Whether this is the only Cadent running. The claim lasts as long as the
/// process does. A platform with no guard yet answers yes.
pub fn single_instance() -> bool {
    #[cfg(windows)]
    return win32::autostart::claim_single_instance();
    #[cfg(target_os = "macos")]
    return darwin::login::claim_single_instance();
    #[cfg(target_os = "linux")]
    return linux::claim_single_instance();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    true
}

/// Ask the Cadent that is already running to show its settings window,
/// which is what starting Cadent a second time means. False where nothing
/// was there to ask, or the platform has no way to ask yet.
pub fn raise_running() -> bool {
    #[cfg(windows)]
    return win32::testing::raise_show();
    #[cfg(target_os = "macos")]
    return darwin::login::raise_running();
    #[cfg(target_os = "linux")]
    return linux::raise_running();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    false
}

/// What a running Cadent is asked for from outside its loop, where the ask
/// does not arrive as a signal or an event of the OS's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Cadent was started a second time: the settings window.
    Settings,
    /// "About Cadent…" in the tray.
    About,
    /// The last notification was clicked.
    Notice,
}

/// Hear those asks. On Linux a second launch knocks on a socket beside the
/// lock, and the tray's menu and the notification service answer on threads
/// of their own. On macOS Notification Center hands over a click on a
/// notice, and the other two arrive as signals. On Windows the OS delivers
/// all three another way and this hears nothing. Called once, by the Cadent that won `single_instance`.
pub fn on_asked(heard: impl Fn(Asked) + Send + Sync + 'static) {
    #[cfg(target_os = "linux")]
    linux::on_asked(heard);
    #[cfg(target_os = "macos")]
    darwin::notices::on_asked(heard);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = heard;
}

/// Whether something is showing Cadent's tray icon. Only Linux can be
/// without: a desktop there may have no tray host, and then Pause and Quit
/// have nowhere to live but the settings window.
pub fn tray_host_present() -> bool {
    #[cfg(target_os = "linux")]
    return linux::tray_host_present();
    #[cfg(not(target_os = "linux"))]
    true
}

/// What the desktop is called, where it is one Cadent names: "KDE Plasma",
/// "GNOME". Only Linux has more than one.
pub fn desktop_name() -> Option<String> {
    #[cfg(target_os = "linux")]
    return linux::desktop_name(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
        .map(str::to_string);
    #[cfg(not(target_os = "linux"))]
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Whole,
    Portal,
    Reduced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paste {
    DataControl,
    Portal,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub struct Session {
    pub wayland: bool,
    pub desktops: Vec<String>,
}

#[cfg(target_os = "linux")]
impl Session {
    pub fn tier(&self) -> Tier {
        if !self.wayland {
            Tier::Whole
        } else if self.desktops.iter().any(|d| d == "gnome") {
            Tier::Reduced
        } else {
            Tier::Portal
        }
    }
}

/// Session type and desktop from the environment. An unset or unknown
/// `XDG_SESSION_TYPE` falls back to which display variable exists, then X11.
#[cfg(target_os = "linux")]
pub fn detect_session(env: &HashMap<String, String>) -> Session {
    let get = |k: &str| env.get(k).map(String::as_str).unwrap_or("");
    let wayland = match get("XDG_SESSION_TYPE").to_lowercase().as_str() {
        "wayland" => true,
        "x11" => false,
        _ => !get("WAYLAND_DISPLAY").is_empty() && get("DISPLAY").is_empty(),
    };
    let desktops = get("XDG_CURRENT_DESKTOP")
        .split(':')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    Session { wayland, desktops }
}

pub const WAYLAND_DEFAULT_COMBO: &str = "<ctrl>+<cmd>+space";
pub const WAYLAND_DEFAULT_CLEANUP_COMBO: &str = "<ctrl>+<cmd>+c";
pub const PASTE_CHORD: &str = if cfg!(target_os = "macos") {
    "cmd+v"
} else {
    "ctrl+v"
};

/// How often the tray is refreshed where a grant or a binding can change
/// under a running process.
pub const HEALTH_POLL: Duration = Duration::from_secs(10);
const NO_HEALTH_POLL: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone)]
pub struct Capabilities {
    pub tier: Tier,
    pub injection_rungs: Vec<&'static str>,
    pub default_strategy: &'static str,
    pub chords_need_key: bool,
    pub hotkey_available: bool,
    pub paste: Option<Paste>,
    pub notes: Vec<String>,
    /// How long the resident loop waits before it looks at the tray again.
    pub health_poll: Duration,
}

pub fn capabilities_for(tier: Tier, hotkey_available: bool, paste: Option<Paste>) -> Capabilities {
    let whole = tier == Tier::Whole;
    let injection_rungs = match (whole, paste.is_some()) {
        (true, _) => vec!["type", "paste"],
        (false, true) => vec!["paste", "type"],
        (false, false) => vec!["type"],
    };
    let mut notes = Vec::new();
    if !whole {
        notes.push(if hotkey_available {
            "Your desktop owns this shortcut; change it in your desktop's shortcut settings.".to_string()
        } else {
            "Your desktop doesn't let apps listen for a global shortcut, so Cadent's hotkey is off in this session.".to_string()
        });
        if paste.is_none() {
            notes
                .push("Pasting isn't available in this session, so Cadent types into every app.".to_string());
        }
    }
    Capabilities {
        tier,
        default_strategy: if whole || paste.is_none() {
            "type"
        } else {
            "clipboard"
        },
        injection_rungs,
        chords_need_key: !whole,
        hotkey_available,
        paste,
        notes,
        health_poll: if whole { NO_HEALTH_POLL } else { HEALTH_POLL },
    }
}

/// A chord the desktop would take and never fire: one with no key to name,
/// or one Linux keeps for switching consoles.
fn desktop_cannot_bind(combo: &str) -> bool {
    crate::keys::is_modifier_only(combo) || crate::keys::switches_console(combo)
}

/// Why a chord the config names will never fire on this OS, however it is
/// listened for. The tier that hears every key keeps such a chord and says
/// so; the tiers where the desktop owns the binding use their default.
pub fn chord_never_fires(combo: &str) -> Option<&'static str> {
    (cfg!(target_os = "linux") && crate::keys::switches_console(combo))
        .then_some(crate::facts::CONSOLE_CHORD_NOTE)
}

/// The chord this run binds. Where the desktop owns the shortcut it needs a
/// key to name, so a modifier-only chord gives way to the tier's default for
/// the run, and so does one Linux keeps for itself; the config file is left
/// as it is.
pub fn runnable_combo(combo: &str, caps: &Capabilities) -> String {
    if caps.chords_need_key && desktop_cannot_bind(combo) {
        WAYLAND_DEFAULT_COMBO.to_string()
    } else {
        combo.to_string()
    }
}

/// The cleanup chord this run binds, by the same rule as `runnable_combo`:
/// the shipped `<ctrl>+<shift>+<alt>` names no key, so where the desktop
/// owns the shortcut the tier's default stands in for the run.
pub fn runnable_cleanup_combo(combo: &str, caps: &Capabilities) -> String {
    if caps.chords_need_key && desktop_cannot_bind(combo) {
        WAYLAND_DEFAULT_CLEANUP_COMBO.to_string()
    } else {
        combo.to_string()
    }
}

pub struct Platform {
    pub capabilities: Capabilities,
    pub keyboard: Arc<dyn Keyboard>,
    pub clipboard: Arc<dyn Clipboard>,
    pub focused_app: Arc<dyn FocusedApp>,
    pub hotkey_tap: Arc<dyn HotkeyTap>,
    pub pill: Option<Arc<dyn Pill>>,
    pub tray_ink_is_dark: bool,
}

#[cfg(windows)]
pub fn create(_data_dir: &std::path::Path) -> Result<Platform, String> {
    win32::create()
}

#[cfg(target_os = "macos")]
pub fn create(_data_dir: &std::path::Path) -> Result<Platform, String> {
    darwin::create()
}

/// Run the resident loop where the OS wants it. AppKit owns the main thread
/// on macOS, so the loop runs on a thread beside it; everywhere else it runs
/// on the caller's.
pub fn host(resident_loop: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    #[cfg(target_os = "macos")]
    return darwin::host(resident_loop);
    #[cfg(not(target_os = "macos"))]
    resident_loop()
}

/// Work a platform does in a copy of the executable, named by its first
/// argument. `None` when the arguments ask for no such thing.
pub fn helper(args: &[String]) -> Option<i32> {
    #[cfg(target_os = "macos")]
    if let [name, pid] = args {
        if name == darwin::leash::ARGUMENT {
            return Some(darwin::leash::hold(pid.parse().unwrap_or(0)));
        }
    }
    let _ = args;
    None
}

/// Tie a child's life to this process's and keep the OS from slowing it,
/// where the platform can do that from outside the child. What comes back
/// holds the tie; dropping it ends the child. A worker that Cadent wrote
/// needs none of this, since it watches its own pipe; a program Cadent did
/// not write has no pipe to watch.
pub fn adopt_child(child: &std::process::Child) -> Option<Box<dyn std::any::Any + Send>> {
    #[cfg(windows)]
    return win32::adopt_child(child);
    #[cfg(target_os = "macos")]
    return darwin::leash::adopt(child);
    #[cfg(target_os = "linux")]
    return linux::adopt_child(child);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = child;
        None
    }
}

/// Physical cores, where the platform has a direct way to count them.
pub fn physical_cores() -> Option<usize> {
    #[cfg(windows)]
    return win32::physical_cores();
    #[cfg(target_os = "linux")]
    return linux::physical_cores();
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

/// Ask the OS not to slow this process down for being in the background.
pub fn keep_full_speed() {
    #[cfg(windows)]
    win32::keep_full_speed();
}

#[cfg(target_os = "linux")]
pub fn create(data_dir: &std::path::Path) -> Result<Platform, String> {
    let env: HashMap<String, String> = std::env::vars().collect();
    let session = detect_session(&env);
    let tier = session.tier();
    linux::ensure_launcher();
    crate::info!("platform: tier {tier:?}, desktops {:?}", session.desktops);
    let gnome = session.desktops.iter().any(|d| d == "gnome");
    let portal = portal::Portal::connect();
    let light_scheme = portal
        .as_ref()
        .ok()
        .map(|p| p.color_scheme_is_light())
        .unwrap_or(false);
    let tray_ink_is_dark = !gnome && light_scheme;
    if tier == Tier::Whole {
        let mut platform = x11::create()?;
        platform.tray_ink_is_dark = tray_ink_is_dark;
        return Ok(platform);
    }
    let portal = portal?;
    portal_input::create(portal, data_dir, tier, tray_ink_is_dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_tier_follows_session_type_and_desktop() {
        let cases = [
            (
                vec![("XDG_SESSION_TYPE", "x11"), ("XDG_CURRENT_DESKTOP", "KDE")],
                Tier::Whole,
            ),
            (
                vec![("XDG_SESSION_TYPE", "wayland"), ("XDG_CURRENT_DESKTOP", "KDE")],
                Tier::Portal,
            ),
            (
                vec![
                    ("XDG_SESSION_TYPE", "wayland"),
                    ("XDG_CURRENT_DESKTOP", "ubuntu:GNOME"),
                ],
                Tier::Reduced,
            ),
            (
                vec![("XDG_SESSION_TYPE", "tty"), ("WAYLAND_DISPLAY", "wayland-0")],
                Tier::Portal,
            ),
            (
                vec![("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")],
                Tier::Whole,
            ),
            (vec![], Tier::Whole),
        ];
        for (pairs, tier) in cases {
            assert_eq!(detect_session(&env(&pairs)).tier(), tier, "{pairs:?}");
        }
    }

    #[test]
    fn the_ladder_follows_the_tier() {
        let whole = capabilities_for(Tier::Whole, true, None);
        assert_eq!(whole.injection_rungs, vec!["type", "paste"]);
        assert_eq!(whole.default_strategy, "type");
        let portal = capabilities_for(Tier::Portal, true, Some(Paste::DataControl));
        assert_eq!(portal.injection_rungs, vec!["paste", "type"]);
        assert_eq!(portal.default_strategy, "clipboard");
        let reduced = capabilities_for(Tier::Reduced, true, None);
        assert_eq!(reduced.injection_rungs, vec!["type"]);
        assert_eq!(reduced.default_strategy, "type");
        assert_eq!(reduced.notes.len(), 2);
        assert_eq!(whole.health_poll, NO_HEALTH_POLL);
        assert_eq!(portal.health_poll, HEALTH_POLL);
    }

    #[test]
    fn a_modifier_only_chord_gives_way_where_the_desktop_owns_the_binding() {
        let portal = capabilities_for(Tier::Portal, true, Some(Paste::DataControl));
        let whole = capabilities_for(Tier::Whole, true, None);
        assert_eq!(runnable_combo("<ctrl>+<cmd>", &portal), WAYLAND_DEFAULT_COMBO);
        assert_eq!(runnable_combo("<ctrl>+<shift>+f9", &portal), "<ctrl>+<shift>+f9");
        assert_eq!(runnable_combo("<ctrl>+<cmd>", &whole), "<ctrl>+<cmd>");
        assert_eq!(
            runnable_cleanup_combo("<ctrl>+<shift>+<alt>", &portal),
            WAYLAND_DEFAULT_CLEANUP_COMBO
        );
        assert_eq!(
            runnable_cleanup_combo("<ctrl>+<shift>+<alt>", &whole),
            "<ctrl>+<shift>+<alt>"
        );
        assert_eq!(
            runnable_cleanup_combo("<ctrl>+<shift>+f10", &portal),
            "<ctrl>+<shift>+f10"
        );
    }

    #[test]
    fn a_chord_linux_keeps_for_consoles_gives_way_too_and_is_said_where_it_cannot() {
        let portal = capabilities_for(Tier::Portal, true, Some(Paste::DataControl));
        let whole = capabilities_for(Tier::Whole, true, None);
        assert_eq!(runnable_combo("<ctrl>+<alt>+f9", &portal), WAYLAND_DEFAULT_COMBO);
        assert_eq!(
            runnable_cleanup_combo("<ctrl>+<alt>+f10", &portal),
            WAYLAND_DEFAULT_CLEANUP_COMBO
        );
        assert_eq!(runnable_combo("<ctrl>+<alt>+f9", &whole), "<ctrl>+<alt>+f9");
        assert_eq!(
            chord_never_fires("<ctrl>+<alt>+f9").is_some(),
            cfg!(target_os = "linux")
        );
        assert_eq!(chord_never_fires("<ctrl>+<shift>+f9"), None);
    }
}
