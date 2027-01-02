//! `config.json` as today's Cadent writes it, parsed tolerantly.
//!
//! Unknown keys are ignored and a wrong-typed value falls back to its default,
//! as `cadent/config.py` does. The file is read once at start; `store.rs`
//! owns every write to it.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Cadent";

/// The folder Cadent keeps its data in, under the user's local data. It is
/// today's app's own folder unless the build says otherwise: a packaged
/// preview is built with `CADENT_DATA_NAME` set, so that it sits beside an
/// installed Cadent and never opens that app's settings, history or models.
pub const DATA_NAME: &str = match option_env!("CADENT_DATA_NAME") {
    Some(name) => name,
    None => APP_NAME,
};

fn set(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The value of `CadentDataFolder` in an `Info.plist`, when it names a plain
/// folder.
pub fn data_folder_named_in(info_plist: &str) -> Option<String> {
    let after_key = info_plist.split("<key>CadentDataFolder</key>").nth(1)?;
    let value = after_key
        .split("<string>")
        .nth(1)?
        .split("</string>")
        .next()?
        .trim();
    (!value.is_empty() && !value.contains(['/', '<', '&']) && value != "." && value != "..")
        .then(|| value.to_string())
}

/// An app bundle may name its own folder under Application Support, so that a
/// build with another bundle identifier never opens the installed app's
/// files. An executable outside a bundle, and a bundle that names nothing,
/// use today's folder.
fn bundle_data_folder() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let executable = std::env::current_exe().ok()?.canonicalize().ok()?;
    let contents = executable
        .parent()
        .filter(|dir| dir.ends_with("MacOS"))?
        .parent()?;
    data_folder_named_in(&std::fs::read_to_string(contents.join("Info.plist")).ok()?)
}

/// Where today's Cadent keeps its files, or `CADENT_DATA_DIR` when that is set.
/// The name Windows knows a packaged build by, which is also on the Start
/// menu shortcut its installer makes. A notification from the tray icon is
/// then the app's, with its name and its own switch in Settings, and not an
/// unnamed program's. A build that no installer wraps has no shortcut to
/// match, so it names nothing and Windows makes up a name from its path.
pub const APP_USER_MODEL_ID: Option<&str> = option_env!("CADENT_APP_USER_MODEL_ID");

pub fn data_dir() -> PathBuf {
    if let Some(dir) = set("CADENT_DATA_DIR") {
        return dir;
    }
    let base = if cfg!(windows) {
        set("LOCALAPPDATA").unwrap_or_else(|| set("USERPROFILE").unwrap_or_default().join("AppData/Local"))
    } else if cfg!(target_os = "macos") {
        let support = set("HOME")
            .unwrap_or_default()
            .join("Library/Application Support");
        if let Some(folder) = bundle_data_folder() {
            return support.join(folder);
        }
        support
    } else {
        set("XDG_DATA_HOME").unwrap_or_else(|| set("HOME").unwrap_or_default().join(".local/share"))
    };
    base.join(DATA_NAME)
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
    pub learned: bool,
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
            learned: false,
        }
    }

    /// The entry as `config.json` holds it, keys in the order today's app
    /// writes them.
    pub fn to_raw(&self) -> Value {
        json!({
            "process": self.process,
            "strategy": self.strategy,
            "paste_chord": self.paste_chord,
            "chunk_size": self.chunk_size,
            "chunk_delay_ms": self.chunk_delay_ms,
            "settle_delay_ms": self.settle_delay_ms,
            "restore_clipboard": self.restore_clipboard,
            "learned": self.learned,
        })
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
    pub vocab_fuzzy_threshold: f64,
    pub vocab_fuzzy_threshold_short: f64,
    pub cleanup_mode: bool,
    pub cleanup_hotkey: String,
    pub llm_model_path: String,
    pub llm_max_tokens: u64,
    /// The least a cleanup may keep of what was said, fillers and stutters
    /// aside, before it is set aside for the words as spoken. Not a key of
    /// today's app: see `cleanup.rs`.
    pub cleanup_min_kept: f64,
    pub llm_runtime: String,
    pub injection_method: Option<String>,
    pub app_overrides: Vec<AppOverride>,
    pub history_enabled: bool,
    pub history_retention_days: u64,
    pub autostart: bool,
    pub setup_complete: bool,
    pub theme: String,
    pub show_overlay: bool,
    pub overlay_position_custom: bool,
    pub overlay_anchor_x: f64,
    pub overlay_anchor_y: f64,
    pub overlay_snap: bool,
}

pub const DEFAULT_CLEANUP_MODEL: &str = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf";

/// Where today's app keeps the cleanup model it downloads.
pub fn default_llm_model_path(data_dir: &Path) -> String {
    data_dir
        .join("models")
        .join("llm")
        .join(DEFAULT_CLEANUP_MODEL)
        .to_string_lossy()
        .into_owned()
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
            vocab_fuzzy_threshold: 0.85,
            vocab_fuzzy_threshold_short: 0.90,
            cleanup_mode: false,
            cleanup_hotkey: "<ctrl>+<shift>+<alt>".into(),
            llm_model_path: default_llm_model_path(&data_dir()),
            llm_max_tokens: 1024,
            cleanup_min_kept: crate::cleanup::DEFAULT_MIN_KEPT,
            llm_runtime: "auto".into(),
            injection_method: None,
            app_overrides: default_overrides(),
            history_enabled: true,
            history_retention_days: 0,
            autostart: false,
            setup_complete: false,
            theme: "system".into(),
            show_overlay: true,
            overlay_position_custom: false,
            overlay_anchor_x: 0.5,
            overlay_anchor_y: 1.0,
            overlay_snap: true,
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

/// A number that is not a boolean; today's app takes an integer where it
/// expects a fraction.
fn number(raw: &Value, key: &str) -> Option<f64> {
    let value = raw.get(key)?;
    if value.is_boolean() {
        return None;
    }
    value.as_f64()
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
        if let Some(flag) = entry.get("learned").and_then(Value::as_bool) {
            item.learned = flag;
        }
        out.push(item);
    }
    out
}

/// A value in `config.json` that could not be used, and what is used instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub field: String,
    pub file_value: String,
    pub used: String,
}

/// A value as a notice shows it: text bare, anything else as JSON writes it.
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn same(field: &str, file: &Value, used: &Value) -> bool {
    if file == used {
        return true;
    }
    if let (Some(a), Some(b)) = (file.as_f64(), used.as_f64()) {
        return !file.is_boolean() && !used.is_boolean() && a == b;
    }
    field == "injection_method"
        && file
            .as_str()
            .is_some_and(|name| Some(canonical_strategy(name)) == used.as_str())
}

/// Every field the file sets to something Cadent could not use: a name that
/// is not one of the choices, a chord that does not parse, text where a
/// number goes. The file is left as it is; the window says so.
pub fn issues(raw: &Value, platform_default_strategy: &str) -> Vec<Issue> {
    parse(raw)
        .to_raw(platform_default_strategy)
        .iter()
        .filter(|(field, _)| *field != "app_overrides")
        .filter_map(|(field, used)| {
            let file = raw.get(field)?;
            (!same(field, file, used)).then(|| Issue {
                field: field.clone(),
                file_value: shown(file),
                used: shown(used),
            })
        })
        .collect()
}

/// The fields in which two configs differ, with the second one's value, as
/// a notice shows them.
pub fn differences(running: &Config, on_disk: &Config) -> Vec<(String, String)> {
    let (running, on_disk) = (running.to_raw("type"), on_disk.to_raw("type"));
    on_disk
        .iter()
        .filter(|(field, value)| running.get(*field) != Some(value))
        .map(|(field, value)| {
            let value = if field == "app_overrides" {
                "a different list".to_string()
            } else {
                shown(value)
            };
            (field.clone(), value)
        })
        .collect()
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
    for (name, slot) in [
        ("vocab_fuzzy_threshold", &mut cfg.vocab_fuzzy_threshold),
        (
            "vocab_fuzzy_threshold_short",
            &mut cfg.vocab_fuzzy_threshold_short,
        ),
        ("overlay_anchor_x", &mut cfg.overlay_anchor_x),
        ("overlay_anchor_y", &mut cfg.overlay_anchor_y),
    ] {
        if let Some(v) = number(raw, name) {
            *slot = v;
        }
    }
    for (name, slot) in [
        ("cleanup_mode", &mut cfg.cleanup_mode),
        ("history_enabled", &mut cfg.history_enabled),
        ("autostart", &mut cfg.autostart),
        ("setup_complete", &mut cfg.setup_complete),
        ("show_overlay", &mut cfg.show_overlay),
        ("overlay_position_custom", &mut cfg.overlay_position_custom),
        ("overlay_snap", &mut cfg.overlay_snap),
    ] {
        if let Some(v) = raw.get(name).and_then(Value::as_bool) {
            *slot = v;
        }
    }
    if let Some(v) = string(raw, "cleanup_hotkey") {
        if crate::keys::parse_combo(&v).is_ok() {
            cfg.cleanup_hotkey = v;
        }
    }
    if let Some(v) = string(raw, "llm_model_path") {
        cfg.llm_model_path = v;
    }
    if let Some(v) = number(raw, "cleanup_min_kept") {
        let (least, most) = crate::cleanup::MIN_KEPT_RANGE;
        if (least..=most).contains(&v) {
            cfg.cleanup_min_kept = v;
        }
    }
    if let Some(v) = unsigned(raw, "llm_max_tokens") {
        cfg.llm_max_tokens = v;
    }
    if let Some(v) = string(raw, "llm_runtime") {
        if ["auto", "cpu"].contains(&v.as_str()) {
            cfg.llm_runtime = v;
        }
    }
    if let Some(v) = unsigned(raw, "history_retention_days") {
        cfg.history_retention_days = v;
    }
    if let Some(v) = string(raw, "theme") {
        if ["system", "light", "dark"].contains(&v.as_str()) {
            cfg.theme = v;
        }
    }
    cfg
}

impl Config {
    /// How `app_overrides` is written.
    pub fn overrides_to_raw(&self) -> Value {
        Value::Array(self.app_overrides.iter().map(AppOverride::to_raw).collect())
    }

    /// Every field as plain JSON, in the order today's app writes them. Used
    /// to seed a new file only; an existing file is only ever written a key
    /// at a time. `platform_default_strategy` stands in where no injection
    /// method was chosen, as today's dataclass default does.
    pub fn to_raw(&self, platform_default_strategy: &str) -> Map<String, Value> {
        let injection = self
            .injection_method
            .clone()
            .unwrap_or_else(|| platform_default_strategy.to_string());
        let fields = json!({
            "hotkey": self.hotkey,
            "hotkey_mode": self.hotkey_mode,
            "min_hold_ms": self.min_hold_ms,
            "paused": self.paused,
            "input_device": self.input_device,
            "sample_rate": self.sample_rate,
            "max_utterance_seconds": self.max_utterance_seconds,
            "stt_engine": self.stt_engine,
            "stt_model": self.stt_model,
            "stt_device": self.stt_device,
            "vocab_fuzzy_threshold": self.vocab_fuzzy_threshold,
            "vocab_fuzzy_threshold_short": self.vocab_fuzzy_threshold_short,
            "cleanup_mode": self.cleanup_mode,
            "cleanup_hotkey": self.cleanup_hotkey,
            "llm_model_path": self.llm_model_path,
            "llm_max_tokens": self.llm_max_tokens,
            "cleanup_min_kept": self.cleanup_min_kept,
            "llm_runtime": self.llm_runtime,
            "injection_method": injection,
            "app_overrides": self.overrides_to_raw(),
            "history_enabled": self.history_enabled,
            "history_retention_days": self.history_retention_days,
            "autostart": self.autostart,
            "setup_complete": self.setup_complete,
            "theme": self.theme,
            "show_overlay": self.show_overlay,
            "overlay_position_custom": self.overlay_position_custom,
            "overlay_anchor_x": self.overlay_anchor_x,
            "overlay_anchor_y": self.overlay_anchor_y,
            "overlay_snap": self.overlay_snap,
        });
        match fields {
            Value::Object(map) => map,
            _ => Map::new(),
        }
    }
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

pub const SEED_COMMENT: &str = "Cadent settings. Every value here is also reachable from the Settings window. Keys starting with an underscore are ignored.";
pub const SEED_EDITING: &str = "Edit this file freely. Cadent preserves your edits and never rewrites keys it didn't change. Unlike vocabulary.json, changes here apply the next time Cadent starts.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_the_file_holds_that_cannot_be_used_is_reported_with_what_is_used() {
        let raw = json!({
            "hotkey_mode": "sometimes",
            "theme": "sepia",
            "llm_runtime": "cuda",
            "min_hold_ms": "soon",
            "cleanup_hotkey": "<ctrl>+<nonsense>",
            "paused": "yes",
            "stt_model": "parakeet-tdt-0.6b-v2",
            "min_hold_ms_unknown": 4,
        });
        let found = issues(&raw, "type");
        let by_field = |field: &str| found.iter().find(|issue| issue.field == field).cloned();
        assert_eq!(
            by_field("hotkey_mode"),
            Some(Issue {
                field: "hotkey_mode".into(),
                file_value: "sometimes".into(),
                used: "tap_or_hold".into()
            })
        );
        assert_eq!(by_field("theme").unwrap().used, "system");
        assert_eq!(by_field("llm_runtime").unwrap().used, "auto");
        assert_eq!(by_field("min_hold_ms").unwrap().used, "200");
        assert_eq!(by_field("cleanup_hotkey").unwrap().used, "<ctrl>+<shift>+<alt>");
        assert_eq!(by_field("paused").unwrap().file_value, "yes");
        assert_eq!(found.len(), 6, "{found:?}");
    }

    #[test]
    fn a_file_cadent_wrote_itself_has_nothing_to_report() {
        let seeded = Value::Object(Config::default().to_raw("type"));
        assert_eq!(issues(&seeded, "type"), Vec::new());
        let by_hand = json!({"injection_method": "sendinput", "overlay_anchor_x": 1});
        assert_eq!(issues(&by_hand, "type"), Vec::new());
        assert_eq!(issues(&json!({}), "type"), Vec::new());
    }

    #[test]
    fn two_configs_differ_in_the_fields_that_changed() {
        let running = Config::default();
        let mut on_disk = running.clone();
        assert!(differences(&running, &on_disk).is_empty());
        on_disk.hotkey_mode = "hold".into();
        on_disk.min_hold_ms = 350;
        on_disk.app_overrides.push(AppOverride::new("x.exe", "type"));
        assert_eq!(
            differences(&running, &on_disk),
            vec![
                ("hotkey_mode".to_string(), "hold".to_string()),
                ("min_hold_ms".to_string(), "350".to_string()),
                ("app_overrides".to_string(), "a different list".to_string()),
            ]
        );
    }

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
    fn the_packaged_mac_app_keeps_its_files_apart_from_todays() {
        let folder = data_folder_named_in(include_str!("../packaging/macos/Info.plist"));
        assert_eq!(folder.as_deref(), Some("Cadent Rust"));
        assert_ne!(folder.as_deref(), Some(DATA_NAME));
    }

    #[test]
    fn a_bundle_names_its_data_folder_in_its_info_plist() {
        let plist = "<dict>\n\t<key>CFBundleName</key>\n\t<string>Cadent Rust</string>\n\t<key>CadentDataFolder</key>\n\t<string>Cadent Rust</string>\n</dict>";
        assert_eq!(data_folder_named_in(plist).as_deref(), Some("Cadent Rust"));
        assert_eq!(
            data_folder_named_in("<key>CFBundleName</key><string>Cadent</string>"),
            None
        );
        for unsafe_name in ["../Cadent", "a/b", "", ".."] {
            let plist = format!("<key>CadentDataFolder</key><string>{unsafe_name}</string>");
            assert_eq!(data_folder_named_in(&plist), None, "{unsafe_name:?}");
        }
    }

    #[test]
    fn the_cleanup_floor_is_taken_between_todays_and_everything_and_reported_outside() {
        use crate::cleanup::DEFAULT_MIN_KEPT;
        assert_eq!(parse(&json!({})).cleanup_min_kept, DEFAULT_MIN_KEPT);
        assert_eq!(parse(&json!({"cleanup_min_kept": 0.4})).cleanup_min_kept, 0.4);
        assert_eq!(parse(&json!({"cleanup_min_kept": 1})).cleanup_min_kept, 1.0);
        for unusable in [json!(0.39), json!(1.01), json!(70), json!("most"), json!(true)] {
            let raw = json!({ "cleanup_min_kept": unusable });
            assert_eq!(parse(&raw).cleanup_min_kept, DEFAULT_MIN_KEPT, "{unusable}");
            let found = issues(&raw, "type");
            assert_eq!(found.len(), 1, "{unusable}");
            assert_eq!(found[0].field, "cleanup_min_kept");
            assert_eq!(found[0].used, DEFAULT_MIN_KEPT.to_string());
        }
        assert!(issues(&json!({"cleanup_min_kept": 0.85}), "type").is_empty());
        assert!(issues(&json!({}), "type").is_empty());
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
