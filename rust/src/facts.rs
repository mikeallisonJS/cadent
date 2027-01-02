//! What Cadent's windows say that differs from one OS to the next: the
//! `Capabilities` table of `cadent/platform/base.py`, as far as a window
//! reads it.
//!
//! A window carries no copy of its own about a permission, a modifier's name
//! or where an app list comes from (ADR 0012); it reads this table. The table
//! is a plain function of the OS and the session, so every OS's column is
//! checked by the tests on every OS.

use crate::platform::Tier;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// The one OS grant Cadent needs, and the words each window uses for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permission {
    pub name: &'static str,
    pub banner: &'static str,
    pub wizard_body: &'static str,
    pub action_label: &'static str,
    pub waiting: &'static str,
    pub granted: &'static str,
}

/// What a Mac user is told when a recording holds nothing but zeros, which
/// is what macOS hands an app it has not let use the microphone. Today's
/// words, but for the app by its name: today's runs from a terminal and
/// names that.
pub const MAC_MICROPHONE_HINT: &str = "Nothing was heard. If this keeps happening, check Microphone permission for Cadent in System Settings → Privacy & Security → Microphone.";

/// What to say on Windows of a recording that is nothing but zeros. Windows
/// has no prompt for a desktop program's use of the microphone: a switch in
/// Settings can keep every desktop program from it, and a muted microphone
/// is silence too. Today's app says nothing here.
pub const WINDOWS_MICROPHONE_HINT: &str = "Nothing was heard: the microphone gave only silence. It may be muted, or Windows may be keeping desktop apps from it: Settings → Privacy & security → Microphone → Let desktop apps access your microphone.";

pub const ACCESSIBILITY: Permission = Permission {
    name: "accessibility",
    banner: "Cadent needs the Accessibility permission to type what you dictate. Turn Cadent on under Privacy & Security → Accessibility.",
    wizard_body: "macOS only lets Cadent type into other apps once you grant it Accessibility. In System Settings, turn Cadent on under Privacy & Security → Accessibility, then come back here.",
    action_label: "Open System Settings",
    waiting: "Waiting for the permission — Cadent notices the moment it's granted.",
    granted: "Accessibility is granted — Cadent can type for you.",
};

pub const PORTAL: Permission = Permission {
    name: "portal",
    banner: "Cadent needs your desktop's permission to listen for its shortcut and to type for you. Approve the prompts when your desktop asks.",
    wizard_body: "On this desktop Cadent asks permission to listen for its shortcut and to type what you dictate. Choose Allow in the prompts, then come back here.",
    action_label: "Ask my desktop",
    waiting: "Waiting for the permission — Cadent notices the moment it's granted.",
    granted: "Permission granted — Cadent can listen and type for you.",
};

pub const HOTKEY_OWNED_NOTE: &str =
    "Your desktop owns this shortcut. Cadent asked for the chord below; change it in your desktop's shortcut settings, not here.";
pub const HOTKEY_UNAVAILABLE_NOTE: &str =
    "Your desktop doesn't let apps listen for a global shortcut, so Cadent's hotkey is off in this session.";
pub const CONSOLE_CHORD_NOTE: &str =
    "Linux keeps Ctrl+Alt with F1 to F12 for switching consoles, so that chord never reaches Cadent. Choose another.";
pub const NO_PASTE_NOTE: &str = "Pasting isn't available in this session, so Cadent types into every app.";

pub const DEFAULT_COMBO: &str = "<ctrl>+<cmd>";
pub const DEFAULT_CLEANUP_COMBO: &str = "<ctrl>+<shift>+<alt>";
pub const WAYLAND_DEFAULT_CLEANUP_COMBO: &str = "<ctrl>+<cmd>+c";

/// What a session lets Cadent do, as the resident process found it. Only
/// Linux has more than one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub tier: Tier,
    pub hotkey_available: bool,
    pub paste_available: bool,
    /// "KDE Plasma", "GNOME" and so on, where the desktop is one Cadent names.
    pub desktop_name: Option<String>,
    /// Whether the compositor says which window has the focus.
    pub names_focused_app: bool,
    /// Whether something is showing Cadent's tray icon. Without one, Pause
    /// and Quit have nowhere to live but the settings window.
    pub tray_available: bool,
}

impl Session {
    pub fn whole() -> Session {
        Session {
            tier: Tier::Whole,
            hotkey_available: true,
            paste_available: true,
            desktop_name: None,
            names_focused_app: true,
            tray_available: true,
        }
    }

    /// The session as a child process is told it: `whole,1,1,1,1,KDE Plasma`.
    pub fn to_argument(&self) -> String {
        format!(
            "{},{},{},{},{},{}",
            match self.tier {
                Tier::Whole => "whole",
                Tier::Portal => "portal",
                Tier::Reduced => "reduced",
            },
            self.hotkey_available as u8,
            self.paste_available as u8,
            self.names_focused_app as u8,
            self.tray_available as u8,
            self.desktop_name.as_deref().unwrap_or("")
        )
    }

    /// Anything unreadable is the whole session, which is what a window
    /// opened by hand should assume.
    pub fn from_argument(text: &str) -> Session {
        let mut parts = text.splitn(6, ',');
        let tier = match parts.next() {
            Some("portal") => Tier::Portal,
            Some("reduced") => Tier::Reduced,
            _ => Tier::Whole,
        };
        let mut flag = || parts.next().map(|v| v != "0").unwrap_or(true);
        let (hotkey_available, paste_available, names_focused_app, tray_available) =
            (flag(), flag(), flag(), flag());
        Session {
            tier,
            hotkey_available,
            paste_available,
            names_focused_app,
            tray_available,
            desktop_name: parts.next().filter(|name| !name.is_empty()).map(str::to_string),
        }
    }
}

/// Where the "Add app" box gets what it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// The OS lists running apps with a name and an identity each.
    RunningApps,
    /// Executable names: the apps in history first, then what is running.
    HistoryThenProcesses,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub os: Os,
    pub autostart_label: &'static str,
    pub modifier_captions: &'static [(&'static str, &'static str)],
    pub permission: Option<Permission>,
    pub paste_chord: &'static str,
    pub app_identity_placeholder: &'static str,
    pub app_source: AppSource,
    pub mic_permission_hint: Option<&'static str>,
    pub theme_subtitle: &'static str,
    pub high_contrast_reason: &'static str,
    pub per_app_overrides: bool,
    pub auto_learn_overrides: bool,
    pub show_runtime_combo: bool,
    pub has_overlay: bool,
    pub tray_click_toggles_pause: bool,
    pub support_tier_summary: Option<String>,
    pub default_combo: &'static str,
    pub default_cleanup_combo: &'static str,
    pub chords_need_key: bool,
    pub hotkey_available: bool,
    pub hotkey_note: Option<&'static str>,
    pub paste_note: Option<&'static str>,
}

const WINDOWS_CAPTIONS: [(&str, &str); 6] = [
    ("ctrl", "Ctrl"),
    ("shift", "Shift"),
    ("alt", "Alt"),
    ("option", "Alt"),
    ("win", "Win"),
    ("cmd", "Win"),
];
const MAC_CAPTIONS: [(&str, &str); 6] = [
    ("ctrl", "Ctrl"),
    ("shift", "Shift"),
    ("alt", "Option"),
    ("option", "Option"),
    ("win", "Cmd"),
    ("cmd", "Cmd"),
];
const LINUX_CAPTIONS: [(&str, &str); 7] = [
    ("ctrl", "Ctrl"),
    ("shift", "Shift"),
    ("alt", "Alt"),
    ("option", "Alt"),
    ("win", "Super"),
    ("cmd", "Super"),
    ("space", "Space"),
];

fn tier_summary(session: &Session, x11: bool) -> String {
    let mut place = format!("{} session", if x11 { "X11" } else { "Wayland" });
    if let Some(name) = &session.desktop_name {
        place.push_str(&format!(" on {name}"));
    }
    match session.tier {
        Tier::Whole => format!("{place} — Whole support: everything Cadent does works here."),
        Tier::Portal => format!(
            "{place} — Portal support: your desktop owns the hotkey, Cadent won't learn on its own which apps need pasting, and there's no overlay."
        ),
        Tier::Reduced => format!("{place} — Reduced support: no overlay, no per-app overrides."),
    }
}

pub fn facts(os: Os, session: &Session) -> Facts {
    match os {
        Os::Windows => Facts {
            os,
            autostart_label: "Start with Windows",
            modifier_captions: &WINDOWS_CAPTIONS,
            permission: None,
            paste_chord: "ctrl+v",
            app_identity_placeholder: "app.exe",
            app_source: AppSource::HistoryThenProcesses,
            mic_permission_hint: Some(WINDOWS_MICROPHONE_HINT),
            theme_subtitle: "Follows your Windows app colour mode",
            high_contrast_reason:
                "Windows is using a contrast theme, so Cadent is following your system colours",
            per_app_overrides: true,
            auto_learn_overrides: true,
            show_runtime_combo: true,
            has_overlay: true,
            tray_click_toggles_pause: true,
            support_tier_summary: None,
            default_combo: DEFAULT_COMBO,
            default_cleanup_combo: DEFAULT_CLEANUP_COMBO,
            chords_need_key: false,
            hotkey_available: true,
            hotkey_note: None,
            paste_note: None,
        },
        Os::Mac => Facts {
            os,
            autostart_label: "Start at login",
            modifier_captions: &MAC_CAPTIONS,
            permission: Some(ACCESSIBILITY),
            paste_chord: "cmd+v",
            app_identity_placeholder: "com.example.app",
            app_source: AppSource::RunningApps,
            mic_permission_hint: Some(MAC_MICROPHONE_HINT),
            theme_subtitle: "Follows your Mac's Appearance setting",
            high_contrast_reason:
                "macOS is set to increase contrast, so Cadent is following your system colours",
            per_app_overrides: true,
            auto_learn_overrides: false,
            show_runtime_combo: false,
            has_overlay: true,
            tray_click_toggles_pause: false,
            support_tier_summary: None,
            default_combo: DEFAULT_COMBO,
            default_cleanup_combo: DEFAULT_CLEANUP_COMBO,
            chords_need_key: false,
            hotkey_available: true,
            hotkey_note: None,
            paste_note: None,
        },
        Os::Linux => {
            let whole = session.tier == Tier::Whole;
            let reduced = session.tier == Tier::Reduced;
            Facts {
                os,
                autostart_label: "Start at login",
                modifier_captions: &LINUX_CAPTIONS,
                permission: (!whole && session.hotkey_available).then_some(PORTAL),
                paste_chord: "ctrl+v",
                app_identity_placeholder: "org.mozilla.firefox",
                app_source: AppSource::RunningApps,
                mic_permission_hint: None,
                theme_subtitle: "Follows your desktop's colour scheme",
                high_contrast_reason:
                    "Your desktop is set to higher contrast, so Cadent is following your system colours",
                per_app_overrides: whole || (!reduced && session.names_focused_app),
                auto_learn_overrides: whole,
                show_runtime_combo: true,
                has_overlay: whole,
                tray_click_toggles_pause: false,
                support_tier_summary: Some(tier_summary(session, whole)),
                default_combo: if whole {
                    DEFAULT_COMBO
                } else {
                    crate::platform::WAYLAND_DEFAULT_COMBO
                },
                default_cleanup_combo: if whole {
                    DEFAULT_CLEANUP_COMBO
                } else {
                    WAYLAND_DEFAULT_CLEANUP_COMBO
                },
                chords_need_key: !whole,
                hotkey_available: session.hotkey_available,
                hotkey_note: match (whole, session.hotkey_available) {
                    (true, _) => None,
                    (false, true) => Some(HOTKEY_OWNED_NOTE),
                    (false, false) => Some(HOTKEY_UNAVAILABLE_NOTE),
                },
                paste_note: (!whole && !session.paste_available).then_some(NO_PASTE_NOTE),
            }
        }
    }
}

const TERMINAL_REASON: &str = "Cadent ships this rule because terminals don't bind Ctrl+V.";

/// Why Cadent ships the rule for this app, for the line that follows its
/// removal. Only Windows ships rules.
pub fn default_override_reason(os: Os, process: &str) -> Option<&'static str> {
    if os != Os::Windows {
        return None;
    }
    match process.to_lowercase().as_str() {
        "windowsterminal.exe"
        | "wt.exe"
        | "conhost.exe"
        | "openconsole.exe"
        | "mintty.exe"
        | "alacritty.exe"
        | "wezterm-gui.exe" => Some(TERMINAL_REASON),
        "mstsc.exe" => Some("Cadent ships this rule because Remote Desktop drops synthetic keystrokes."),
        "notepad.exe" => Some("Cadent ships this rule because Notepad scrambles typed text."),
        _ => None,
    }
}

fn caption(part: &str, captions: &[(&str, &str)]) -> String {
    let named = |name: &str| {
        captions
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, word)| *word)
    };
    if let Some(word) = named(part) {
        return word.to_string();
    }
    for (side, word) in [("l", "Left"), ("r", "Right")] {
        let base = part
            .strip_prefix(side)
            .filter(|rest| named(rest).is_some())
            .or_else(|| {
                part.strip_suffix(&format!("_{side}"))
                    .filter(|rest| named(rest).is_some())
            });
        if let Some(base) = base.and_then(named) {
            return format!("{word} {base}");
        }
    }
    part.to_uppercase()
}

/// A stored chord for a person to read: `<ctrl>+<cmd>` is "Ctrl+Win" on
/// Windows and "Ctrl+Cmd" on a Mac. A part nobody named is upper-cased
/// rather than refused; this is display copy.
pub fn describe_combo(combo: &str, captions: &[(&str, &str)]) -> String {
    combo
        .to_lowercase()
        .split('+')
        .map(|part| part.trim().trim_matches(|c| c == '<' || c == '>').to_string())
        .filter(|part| !part.is_empty())
        .map(|part| caption(&part, captions))
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux(tier: Tier, hotkey: bool, paste: bool) -> Facts {
        facts(
            Os::Linux,
            &Session {
                tier,
                hotkey_available: hotkey,
                paste_available: paste,
                desktop_name: Some("KDE Plasma".into()),
                names_focused_app: true,
                tray_available: true,
            },
        )
    }

    #[test]
    fn only_a_platform_with_a_grant_carries_permission_copy() {
        assert_eq!(facts(Os::Windows, &Session::whole()).permission, None);
        assert_eq!(
            facts(Os::Mac, &Session::whole()).permission.unwrap().action_label,
            "Open System Settings"
        );
        assert_eq!(linux(Tier::Whole, true, true).permission, None);
        assert_eq!(
            linux(Tier::Portal, true, true).permission.unwrap().action_label,
            "Ask my desktop"
        );
        assert_eq!(linux(Tier::Portal, false, true).permission, None);
    }

    #[test]
    fn a_chord_is_described_in_the_platforms_own_words() {
        let windows = facts(Os::Windows, &Session::whole()).modifier_captions;
        let mac = facts(Os::Mac, &Session::whole()).modifier_captions;
        let linux = linux(Tier::Whole, true, true).modifier_captions;
        assert_eq!(describe_combo("<ctrl>+<cmd>", windows), "Ctrl+Win");
        assert_eq!(describe_combo("<ctrl>+<cmd>", mac), "Ctrl+Cmd");
        assert_eq!(describe_combo("<ctrl>+<cmd>+space", linux), "Ctrl+Super+Space");
        assert_eq!(describe_combo("<ctrl>+<alt>+f9", mac), "Ctrl+Option+F9");
        assert_eq!(describe_combo("<rctrl>+<lcmd>", windows), "Right Ctrl+Left Win");
        assert_eq!(describe_combo("<ctrl_r>+a", windows), "Right Ctrl+A");
        assert_eq!(describe_combo(" <CTRL> + <Shift> ", windows), "Ctrl+Shift");
        assert_eq!(describe_combo("<hyper>+q", windows), "HYPER+Q");
    }

    #[test]
    fn autostart_is_called_what_the_platform_calls_it() {
        assert_eq!(
            facts(Os::Windows, &Session::whole()).autostart_label,
            "Start with Windows"
        );
        assert_eq!(
            facts(Os::Mac, &Session::whole()).autostart_label,
            "Start at login"
        );
        assert_eq!(linux(Tier::Portal, true, true).autostart_label, "Start at login");
    }

    #[test]
    fn the_app_picker_lists_running_apps_except_on_windows() {
        let windows = facts(Os::Windows, &Session::whole());
        assert_eq!(windows.app_source, AppSource::HistoryThenProcesses);
        assert_eq!(windows.app_identity_placeholder, "app.exe");
        assert_eq!(
            facts(Os::Mac, &Session::whole()).app_source,
            AppSource::RunningApps
        );
        assert_eq!(
            linux(Tier::Whole, true, true).app_identity_placeholder,
            "org.mozilla.firefox"
        );
    }

    #[test]
    fn a_wayland_session_says_what_it_cannot_do() {
        let portal = linux(Tier::Portal, true, false);
        assert_eq!(portal.hotkey_note, Some(HOTKEY_OWNED_NOTE));
        assert_eq!(portal.paste_note, Some(NO_PASTE_NOTE));
        assert!(portal.chords_need_key);
        assert!(!portal.has_overlay);
        assert_eq!(portal.default_combo, "<ctrl>+<cmd>+space");
        assert_eq!(
            portal.support_tier_summary.as_deref(),
            Some("Wayland session on KDE Plasma — Portal support: your desktop owns the hotkey, Cadent won't learn on its own which apps need pasting, and there's no overlay.")
        );
        assert_eq!(
            linux(Tier::Portal, false, true).hotkey_note,
            Some(HOTKEY_UNAVAILABLE_NOTE)
        );
        let reduced = linux(Tier::Reduced, true, true);
        assert!(!reduced.per_app_overrides);
        let whole = linux(Tier::Whole, true, true);
        assert_eq!(whole.hotkey_note, None);
        assert_eq!(
            whole.support_tier_summary.as_deref(),
            Some("X11 session on KDE Plasma — Whole support: everything Cadent does works here.")
        );
    }

    #[test]
    fn a_shipped_rule_says_why_it_ships() {
        assert_eq!(
            default_override_reason(Os::Windows, "WindowsTerminal.exe"),
            Some(TERMINAL_REASON)
        );
        assert!(default_override_reason(Os::Windows, "notepad.exe")
            .unwrap()
            .contains("scrambles"));
        assert_eq!(default_override_reason(Os::Windows, "code.exe"), None);
        assert_eq!(default_override_reason(Os::Mac, "notepad.exe"), None);
    }

    #[test]
    fn a_session_survives_the_command_line() {
        let session = Session {
            tier: Tier::Portal,
            hotkey_available: false,
            paste_available: true,
            desktop_name: Some("KDE Plasma, 6".into()),
            names_focused_app: false,
            tray_available: false,
        };
        assert_eq!(Session::from_argument(&session.to_argument()), session);
        assert_eq!(
            Session::from_argument(&Session::whole().to_argument()),
            Session::whole()
        );
        assert_eq!(Session::from_argument("nonsense"), Session::whole());
    }
}
