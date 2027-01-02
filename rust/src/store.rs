//! The owner of `config.json`: per-key writes, atomic, and a refusal to
//! destroy a file it cannot read. `cadent/config_store.py`, ported.
//!
//! A write reads what is on disk now, changes only the keys it was given, and
//! replaces the file through a temporary one. So comments, unknown keys, key
//! order and edits made by hand to other keys all survive, and the bytes are
//! the ones today's app writes: two-space indent, non-ASCII left as it is, a
//! trailing newline.

use crate::config::{self, Config, SEED_COMMENT, SEED_EDITING};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct ConfigStore {
    path: PathBuf,
    /// False when the file exists and is not a JSON object. Nothing is
    /// written to it then; changes last for this run only.
    pub readable: bool,
}

/// A JSON object as today's app serialises it.
pub fn to_text(raw: &Map<String, Value>) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"  ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    if serde::Serialize::serialize(raw, &mut serializer).is_err() {
        return String::from("{}\n");
    }
    let mut text = String::from_utf8(out).unwrap_or_else(|_| String::from("{}"));
    text.push('\n');
    text
}

/// Write through a temporary file and a rename, so a crash mid-write cannot
/// truncate the file.
pub fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let temporary = path.with_file_name(name);
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

/// The file as it is on disk now, or `None` when it is there and is not a
/// JSON object. A file that does not exist yet is an empty object.
pub fn read_raw(path: &Path) -> Option<Map<String, Value>> {
    let (raw, readable) = read(path);
    readable.then_some(raw)
}

fn read(path: &Path) -> (Map<String, Value>, bool) {
    if !path.exists() {
        return (Map::new(), true);
    }
    let parsed = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    match parsed {
        Some(Value::Object(map)) => (map, true),
        _ => (Map::new(), false),
    }
}

impl ConfigStore {
    /// Read the file into a `Config`. A file that does not exist yet is
    /// seeded with every default, as today's app seeds it.
    pub fn open(path: &Path, platform_default_strategy: &str) -> (ConfigStore, Config) {
        let (raw, readable) = read(path);
        if !readable {
            crate::warn!("{} is not a JSON object; running on defaults", path.display());
        }
        let cfg = config::parse(&Value::Object(raw));
        let store = ConfigStore {
            path: path.to_path_buf(),
            readable,
        };
        if readable && !path.exists() {
            let mut seed = Map::new();
            seed.insert("_comment".into(), SEED_COMMENT.into());
            seed.insert("_editing".into(), SEED_EDITING.into());
            seed.extend(cfg.to_raw(platform_default_strategy));
            if let Err(e) = write_atomically(path, &to_text(&seed)) {
                crate::warn!("could not seed {}: {e}", path.display());
            }
        }
        (store, cfg)
    }

    /// Project these fields onto the file, leaving every other key as it is
    /// on disk now.
    pub fn set(&mut self, delta: &[(&str, Value)]) {
        let (mut raw, readable) = read(&self.path);
        self.readable = readable;
        if !readable {
            crate::info!(
                "config.json is unreadable; {} applied to this session only",
                delta.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")
            );
            return;
        }
        for (key, value) in delta {
            raw.insert((*key).to_string(), value.clone());
        }
        if let Err(e) = write_atomically(&self.path, &to_text(&raw)) {
            crate::warn!("could not write {}: {e}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.json")
    }

    #[test]
    fn a_missing_file_is_seeded_with_comments_first_and_every_field() {
        let path = scratch("seed");
        let (store, cfg) = ConfigStore::open(&path, "type");
        assert!(store.readable);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"_comment\": \"Cadent settings."));
        assert!(text.ends_with("}\n"));
        let raw: Map<String, Value> = serde_json::from_str(&text).unwrap();
        let keys: Vec<&str> = raw.keys().map(String::as_str).collect();
        assert_eq!(
            &keys[..5],
            ["_comment", "_editing", "hotkey", "hotkey_mode", "min_hold_ms"]
        );
        assert_eq!(keys.last(), Some(&"overlay_snap"));
        assert_eq!(keys.len(), 32);
        assert_eq!(raw["injection_method"], "type");
        assert_eq!(raw["input_device"], Value::Null);
        assert_eq!(raw["vocab_fuzzy_threshold_short"], json!(0.9));
        assert_eq!(config::parse(&Value::Object(raw)).hotkey, cfg.hotkey);
    }

    #[test]
    fn a_write_touches_only_its_own_keys_and_keeps_the_order() {
        let path = scratch("delta");
        let before = "{\n  \"_comment\": \"mine — ✓\",\n  \"paused\": false,\n  \"zebra\": [\n    1,\n    2\n  ],\n  \"hotkey\": \"<ctrl>+<alt>+f9\",\n  \"overlay_anchor_x\": 0.25\n}\n";
        std::fs::write(&path, before).unwrap();
        let (mut store, _) = ConfigStore::open(&path, "type");
        store.set(&[("paused", json!(true))]);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before.replace("false", "true")
        );
        store.set(&[("cleanup_mode", json!(true))]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("  \"overlay_anchor_x\": 0.25,\n  \"cleanup_mode\": true\n}\n"));
        assert!(!path.with_file_name("config.json.tmp").exists());
    }

    #[test]
    fn an_edit_made_by_hand_between_writes_survives() {
        let path = scratch("external");
        std::fs::write(&path, "{\"paused\": false}").unwrap();
        let (mut store, _) = ConfigStore::open(&path, "type");
        std::fs::write(&path, "{\"paused\": false, \"hotkey\": \"<ctrl>+f8\"}").unwrap();
        store.set(&[("paused", json!(true))]);
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw, json!({"paused": true, "hotkey": "<ctrl>+f8"}));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_written() {
        let path = scratch("broken");
        std::fs::write(&path, "{broken").unwrap();
        let (mut store, cfg) = ConfigStore::open(&path, "type");
        assert!(!store.readable);
        assert_eq!(cfg.hotkey, Config::default().hotkey);
        store.set(&[("paused", json!(true))]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{broken");
    }

    #[test]
    fn a_learned_override_is_written_as_todays_app_writes_it() {
        let path = scratch("learned");
        std::fs::write(&path, "{\"app_overrides\": []}").unwrap();
        let (mut store, mut cfg) = ConfigStore::open(&path, "type");
        cfg.app_overrides.push(config::AppOverride {
            learned: true,
            ..config::AppOverride::new("slack.exe", "clipboard")
        });
        store.set(&[("app_overrides", cfg.overrides_to_raw())]);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"app_overrides\": [\n    {\n      \"process\": \"slack.exe\",\n      \"strategy\": \"clipboard\",\n      \"paste_chord\": \"\",\n      \"chunk_size\": 0,\n      \"chunk_delay_ms\": 0,\n      \"settle_delay_ms\": 150,\n      \"restore_clipboard\": true,\n      \"learned\": true\n    }\n  ]\n}\n"
        );
        let (_, again) = ConfigStore::open(&path, "type");
        assert_eq!(again.app_overrides, cfg.app_overrides);
    }
}
