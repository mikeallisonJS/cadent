//! `config.json` as today's Cadent writes it, parsed tolerantly and never written.
//!
//! Unknown keys are ignored and a wrong-typed value falls back to its default,
//! as `cadent/config.py` does. The prototype has no settings window, so the
//! file is read once at start.

use serde_json::Value;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Cadent";

fn set(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Where today's Cadent keeps its files, or `CADENT_DATA_DIR` when that is set.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = set("CADENT_DATA_DIR") {
        return dir;
    }
    let base = if cfg!(windows) {
        set("LOCALAPPDATA").unwrap_or_else(|| set("USERPROFILE").unwrap_or_default().join("AppData/Local"))
    } else if cfg!(target_os = "macos") {
        set("HOME")
            .unwrap_or_default()
            .join("Library/Application Support")
    } else {
        set("XDG_DATA_HOME").unwrap_or_else(|| set("HOME").unwrap_or_default().join(".local/share"))
    };
    base.join(APP_NAME)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppOverride {
    pub process: String,
    pub strategy: String,
    pub paste_chord: String,
    pub chunk_size: usize,
    pub chunk_delay_ms: u64,
    pub settle_delay_ms: u64,
    pub restore_clipboard: bool,
}

impl AppOverride {
    pub fn new(process: &str, strategy: &str) -> Self {
        AppOverride {
            process: process.to_string(),
            strategy: strategy.to_string(),
            paste_chord: String::new(),
            chunk_size: 0,
            chunk_delay_ms: 0,
            settle_delay_ms: 150,
            restore_clipboard: true,
        }
    }

    pub fn effective_restore_clipboard(&self) -> bool {
        self.restore_clipboard && self.strategy != "clipboard-no-restore"
    }
}

pub const INJECTION_STRATEGIES: [&str; 4] = ["type", "clipboard", "clipboard-no-restore", "notify-only"];

pub fn canonical_strategy(strategy: &str) -> &str {
    if strategy == "sendinput" {
        "type"
    } else {
        strategy
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub hotkey: String,
    pub hotkey_mode: String,
    pub min_hold_ms: u64,
    pub paused: bool,
    pub input_device: Option<String>,
    pub sample_rate: u32,
    pub max_utterance_seconds: u32,
    pub stt_engine: String,
    pub stt_model: String,
    pub stt_device: String,
    pub injection_method: Option<String>,
    pub app_overrides: Vec<AppOverride>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            hotkey: "<ctrl>+<cmd>".into(),
            hotkey_mode: "tap_or_hold".into(),
            min_hold_ms: 200,
            paused: false,
            input_device: None,
            sample_rate: 16_000,
            max_utterance_seconds: 120,
            stt_engine: "faster-whisper".into(),
            stt_model: "distil-small.en".into(),
            stt_device: "auto".into(),
            injection_method: None,
            app_overrides: default_overrides(),
        }
    }
}

fn string(raw: &Value, key: &str) -> Option<String> {
    raw.get(key)?.as_str().map(str::to_string)
}

fn unsigned(raw: &Value, key: &str) -> Option<u64> {
    let value = raw.get(key)?;
    if value.is_boolean() {
        return None;
    }
    value.as_u64()
}

const WINDOWS_TERMINALS: [&str; 7] = [
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "openconsole.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
];

/// The rules Cadent ships for Windows, each from a measured sweep: terminals
/// do not bind Ctrl+V, Remote Desktop drops synthetic keystrokes, and Notepad
/// scrambles typed text.
pub fn windows_default_overrides() -> Vec<AppOverride> {
    let mut overrides: Vec<AppOverride> = WINDOWS_TERMINALS
        .iter()
        .map(|process| AppOverride {
            paste_chord: "ctrl+shift+v".into(),
            ..AppOverride::new(process, "clipboard")
        })
        .collect();
    overrides.push(AppOverride::new("mstsc.exe", "clipboard"));
    overrides.push(AppOverride {
        settle_delay_ms: 500,
        ..AppOverride::new("notepad.exe", "clipboard")
    });
    overrides
}

/// What a config file with no usable `app_overrides` list gets.
fn default_overrides() -> Vec<AppOverride> {
    if cfg!(windows) {
        windows_default_overrides()
    } else {
        Vec::new()
    }
}

fn parse_overrides(raw: Option<&Value>) -> Vec<AppOverride> {
    let Some(entries) = raw.and_then(Value::as_array) else {
        return default_overrides();
    };
    let mut out = Vec::new();
    for entry in entries {
        let Some(process) = entry.get("process").and_then(Value::as_str) else {
            continue;
        };
        if process.is_empty() {
            continue;
        }
        let strategy = string(entry, "strategy").unwrap_or_else(|| "clipboard".into());
        let mut item = AppOverride::new(process, canonical_strategy(&strategy));
        if let Some(chord) = string(entry, "paste_chord") {
            item.paste_chord = chord;
        }
        if let Some(n) = unsigned(entry, "chunk_size") {
            item.chunk_size = n as usize;
        }
        if let Some(n) = unsigned(entry, "chunk_delay_ms") {
            item.chunk_delay_ms = n;
        }
        if let Some(n) = unsigned(entry, "settle_delay_ms") {
            item.settle_delay_ms = n;
        }
        if let Some(flag) = entry.get("restore_clipboard").and_then(Value::as_bool) {
            item.restore_clipboard = flag;
        }
        out.push(item);
    }
    out
}

pub fn parse(raw: &Value) -> Config {
    let mut cfg = Config::default();
    if let Some(v) = string(raw, "hotkey") {
        cfg.hotkey = v;
    }
    if let Some(v) = string(raw, "hotkey_mode") {
        if ["hold", "toggle", "tap_or_hold"].contains(&v.as_str()) {
            cfg.hotkey_mode = v;
        }
    }
    if let Some(v) = unsigned(raw, "min_hold_ms") {
        cfg.min_hold_ms = v;
    }
    if let Some(v) = raw.get("paused").and_then(Value::as_bool) {
        cfg.paused = v;
    }
    cfg.input_device = string(raw, "input_device");
    if let Some(v) = unsigned(raw, "sample_rate") {
        cfg.sample_rate = v as u32;
    }
    if let Some(v) = unsigned(raw, "max_utterance_seconds") {
        cfg.max_utterance_seconds = v as u32;
    }
    if let Some(v) = string(raw, "stt_engine") {
        cfg.stt_engine = v;
    }
    if let Some(v) = string(raw, "stt_model") {
        cfg.stt_model = v;
    }
    if let Some(v) = string(raw, "stt_device") {
        cfg.stt_device = v;
    }
    cfg.injection_method = string(raw, "injection_method")
        .map(|s| canonical_strategy(&s).to_string())
        .filter(|s| INJECTION_STRATEGIES.contains(&s.as_str()));
    cfg.app_overrides = parse_overrides(raw.get("app_overrides"));
    cfg
}

pub fn load(path: &Path) -> Config {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(raw) if raw.is_object() => parse(&raw),
            _ => {
                crate::warn!("{} is not a JSON object; using defaults", path.display());
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_keys_todays_app_writes() {
        let raw: Value = serde_json::from_str(
            r#"{"_comment": "x", "hotkey": "<ctrl>+<alt>+f9", "hotkey_mode": "hold",
                "min_hold_ms": 150, "sample_rate": 16000, "stt_engine": "parakeet",
                "stt_model": "parakeet-tdt-0.6b-v2", "stt_device": "cuda",
                "injection_method": "sendinput", "theme": "dark",
                "app_overrides": [{"process": "org.kde.konsole", "strategy": "clipboard",
                                   "paste_chord": "ctrl+shift+v", "learned": true},
                                  {"strategy": "type"}, 7]}"#,
        )
        .unwrap();
        let cfg = parse(&raw);
        assert_eq!(cfg.hotkey, "<ctrl>+<alt>+f9");
        assert_eq!(cfg.hotkey_mode, "hold");
        assert_eq!(cfg.min_hold_ms, 150);
        assert_eq!(cfg.stt_model, "parakeet-tdt-0.6b-v2");
        assert_eq!(cfg.injection_method.as_deref(), Some("type"));
        assert_eq!(cfg.app_overrides.len(), 1);
        assert_eq!(cfg.app_overrides[0].paste_chord, "ctrl+shift+v");
    }

    #[test]
    fn windows_ships_its_measured_rules() {
        let rules = windows_default_overrides();
        assert_eq!(rules.len(), 9);
        let terminal = rules.iter().find(|r| r.process == "windowsterminal.exe").unwrap();
        assert_eq!(
            (terminal.strategy.as_str(), terminal.paste_chord.as_str()),
            ("clipboard", "ctrl+shift+v")
        );
        let notepad = rules.iter().find(|r| r.process == "notepad.exe").unwrap();
        assert_eq!(notepad.settle_delay_ms, 500);
        let parsed = parse(&serde_json::json!({"app_overrides": []}));
        assert!(parsed.app_overrides.is_empty());
        let absent = parse(&serde_json::json!({}));
        assert_eq!(absent.app_overrides.len(), if cfg!(windows) { 9 } else { 0 });
    }

    #[test]
    fn a_wrong_typed_value_falls_back_to_its_default() {
        let raw: Value =
            serde_json::from_str(r#"{"min_hold_ms": "soon", "hotkey_mode": "sometimes", "paused": 1}"#)
                .unwrap();
        let cfg = parse(&raw);
        assert_eq!(cfg.min_hold_ms, 200);
        assert_eq!(cfg.hotkey_mode, "tap_or_hold");
        assert!(!cfg.paused);
    }
}
