//! Row-by-row writes to `vocabulary.json` and `snippets.json`:
//! `cadent/jsonstore.py`, ported.
//!
//! A write reads what is on disk now, changes one row, and replaces the file
//! through a temporary one. So `_comment`, `_editing`, unknown keys, key
//! order and an edit made by hand to another row all survive. Both files are
//! read again at the start of every dictation, so writing one is applying it.
//!
//! Nothing here refuses an edit. Two terms that collide are both written;
//! warning about it is the window's job.

use crate::store::{to_text, write_atomically};
use serde_json::{json, Map, Value};
use std::path::Path;

/// The file as it is on disk. `Err` says why it cannot be read, and then
/// nothing may be written to it.
pub fn read_raw(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!(
            "{} is not a JSON object",
            path.file_name().unwrap_or_default().to_string_lossy()
        )),
        Err(e) => Err(e.to_string()),
    }
}

fn write_raw(path: &Path, raw: &Map<String, Value>) -> Result<(), String> {
    write_atomically(path, &to_text(raw)).map_err(|e| e.to_string())
}

fn entry_term(entry: &Value) -> Option<String> {
    let term = match entry {
        Value::String(term) => term.as_str(),
        Value::Object(fields) => fields.get("term")?.as_str()?,
        _ => return None,
    };
    let term = term.trim();
    (!term.is_empty()).then(|| term.to_string())
}

fn make_entry(term: &str, sounds_like: &[String]) -> Value {
    let aliases: Vec<&str> = sounds_like
        .iter()
        .map(|alias| alias.trim())
        .filter(|alias| !alias.is_empty())
        .collect();
    if aliases.is_empty() {
        json!(term)
    } else {
        json!({"term": term, "soundsLike": aliases})
    }
}

fn terms_of(raw: &Map<String, Value>) -> Vec<Value> {
    raw.get("terms")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Add a term or edit one. A new term goes last: order is priority, so it
/// must not push another down.
pub fn upsert_term(
    path: &Path,
    term: &str,
    sounds_like: &[String],
    replacing: Option<&str>,
) -> Result<(), String> {
    let mut raw = read_raw(path)?;
    let mut terms = terms_of(&raw);
    let target = replacing.unwrap_or(term);
    let entry = make_entry(term, sounds_like);
    match terms
        .iter()
        .position(|existing| entry_term(existing).as_deref() == Some(target))
    {
        Some(index) => terms[index] = entry,
        None => terms.push(entry),
    }
    raw.insert("terms".into(), Value::Array(terms));
    write_raw(path, &raw)
}

pub fn remove_term(path: &Path, term: &str) -> Result<(), String> {
    let mut raw = read_raw(path)?;
    let terms: Vec<Value> = terms_of(&raw)
        .into_iter()
        .filter(|entry| entry_term(entry).as_deref() != Some(term))
        .collect();
    raw.insert("terms".into(), Value::Array(terms));
    write_raw(path, &raw)
}

/// Rewrite the order of the rows, and only that. A term the order does not
/// name keeps its place after the ones it does.
pub fn reorder_terms(path: &Path, order: &[String]) -> Result<(), String> {
    let mut raw = read_raw(path)?;
    let existing = terms_of(&raw);
    let mut reordered: Vec<Value> = order
        .iter()
        .filter_map(|term| {
            existing
                .iter()
                .rev()
                .find(|entry| entry_term(entry).as_deref() == Some(term.as_str()))
                .cloned()
        })
        .collect();
    reordered.extend(
        existing
            .iter()
            .filter(|entry| !entry_term(entry).is_some_and(|term| order.contains(&term)))
            .cloned(),
    );
    raw.insert("terms".into(), Value::Array(reordered));
    write_raw(path, &raw)
}

/// Add a snippet or edit one. Renaming a trigger keeps its place in the file.
pub fn upsert_snippet(
    path: &Path,
    trigger: &str,
    replacement: &str,
    replacing: Option<&str>,
) -> Result<(), String> {
    let mut raw = read_raw(path)?;
    match replacing.filter(|old| *old != trigger && raw.contains_key(*old)) {
        Some(old) => {
            raw = raw
                .into_iter()
                .map(|(key, value)| {
                    if key == old {
                        (trigger.to_string(), json!(replacement))
                    } else {
                        (key, value)
                    }
                })
                .collect();
        }
        None => {
            raw.insert(trigger.to_string(), json!(replacement));
        }
    }
    write_raw(path, &raw)
}

pub fn remove_snippet(path: &Path, trigger: &str) -> Result<(), String> {
    let mut raw = read_raw(path)?;
    raw.shift_remove(trigger);
    write_raw(path, &raw)
}

/// The snippets as the file lists them, in its order: every string value
/// whose key does not start with an underscore.
pub fn snippets_in_order(path: &Path) -> Vec<(String, String)> {
    read_raw(path)
        .unwrap_or_default()
        .into_iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .filter_map(|(key, value)| value.as_str().map(|text| (key, text.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-jsonstore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file.json");
        if !text.is_empty() {
            std::fs::write(&path, text).unwrap();
        }
        path
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn a_term_is_written_as_a_string_or_with_its_aliases_and_comments_survive() {
        let path = scratch(
            "terms",
            r#"{"_comment": "mine", "terms": ["Kubernetes"], "extra": 7}"#,
        );
        upsert_term(&path, "Cadent", &["kay dent".into(), " ".into()], None).unwrap();
        upsert_term(&path, "PyTorch", &[], None).unwrap();
        assert_eq!(
            read(&path),
            json!({"_comment": "mine", "terms": ["Kubernetes", {"term": "Cadent", "soundsLike": ["kay dent"]}, "PyTorch"], "extra": 7})
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"_comment\": \"mine\""), "{text}");
        assert!(text.ends_with("}\n"));
    }

    #[test]
    fn editing_a_term_keeps_its_place_and_renaming_replaces_it() {
        let path = scratch("edit", r#"{"terms": ["a", "b", "c"]}"#);
        upsert_term(&path, "b", &["bee".into()], None).unwrap();
        upsert_term(&path, "see", &[], Some("c")).unwrap();
        assert_eq!(
            read(&path),
            json!({"terms": ["a", {"term": "b", "soundsLike": ["bee"]}, "see"]})
        );
    }

    #[test]
    fn removing_and_reordering_touch_only_the_rows() {
        let path = scratch(
            "order",
            r#"{"terms": ["a", {"term": "b", "soundsLike": ["bee"]}, "c", "d"]}"#,
        );
        reorder_terms(&path, &["c".into(), "a".into()]).unwrap();
        assert_eq!(
            read(&path),
            json!({"terms": ["c", "a", {"term": "b", "soundsLike": ["bee"]}, "d"]})
        );
        remove_term(&path, "b").unwrap();
        assert_eq!(read(&path), json!({"terms": ["c", "a", "d"]}));
    }

    #[test]
    fn a_file_that_does_not_exist_yet_is_created_by_the_first_write() {
        let path = scratch("fresh", "");
        upsert_term(&path, "Cadent", &[], None).unwrap();
        assert_eq!(read(&path), json!({"terms": ["Cadent"]}));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_written() {
        let path = scratch("broken", "{not json");
        assert!(upsert_term(&path, "x", &[], None).is_err());
        assert!(upsert_snippet(&path, "x", "y", None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
        let list = scratch("list", "[1, 2]");
        assert_eq!(read_raw(&list).unwrap_err(), "file.json is not a JSON object");
    }

    #[test]
    fn snippets_keep_their_order_and_a_renamed_trigger_keeps_its_place() {
        let path = scratch(
            "snippets",
            r#"{"_comment": "c", "my address": "1 Main St", "sign off": "Thanks"}"#,
        );
        upsert_snippet(&path, "home address", "2 Main St", Some("my address")).unwrap();
        upsert_snippet(&path, "new trigger", "", None).unwrap();
        assert_eq!(
            snippets_in_order(&path),
            vec![
                ("home address".to_string(), "2 Main St".to_string()),
                ("sign off".to_string(), "Thanks".to_string()),
                ("new trigger".to_string(), String::new()),
            ]
        );
        remove_snippet(&path, "sign off").unwrap();
        assert_eq!(snippets_in_order(&path).len(), 2);
        assert_eq!(read(&path)["_comment"], json!("c"));
    }
}
