//! Whole-utterance snippets: dictate a trigger phrase, insert canned text
//! verbatim. `cadent/snippets.py`, ported.
//!
//! `snippets.json` maps trigger to replacement and is re-read at the start of
//! every dictation. A malformed file warns and acts empty; it never blocks a
//! dictation. Keys starting with an underscore are comments.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use unicode_general_category::{get_general_category, GeneralCategory};

pub fn is_punctuation(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::OpenPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::OtherPunctuation
    )
}

/// Lowercase, strip punctuation, collapse whitespace. Triggers and
/// transcripts both pass through this, so a match survives the speech
/// model's punctuation.
pub fn normalize(text: &str) -> String {
    let stripped: String = text.chars().filter(|c| !is_punctuation(*c)).collect();
    stripped
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// `(snippets, warning)`. A missing file is simply empty.
pub fn load(path: &Path) -> (HashMap<String, String>, Option<String>) {
    if !path.exists() {
        return (HashMap::new(), None);
    }
    let name = file_name(path);
    let parsed = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(data) = parsed else {
        return (
            HashMap::new(),
            Some(format!(
                "{name} is not valid JSON — snippets are off for this dictation."
            )),
        );
    };
    let Value::Object(entries) = data else {
        return (
            HashMap::new(),
            Some(format!(
                "{name} must be a JSON object of trigger → replacement pairs."
            )),
        );
    };
    let mut table = HashMap::new();
    let mut bad = Vec::new();
    for (trigger, replacement) in &entries {
        if trigger.starts_with('_') {
            continue;
        }
        let Some(replacement) = replacement.as_str() else {
            bad.push(format!("'{trigger}'"));
            continue;
        };
        let key = normalize(trigger);
        if !key.is_empty() {
            table.insert(key, replacement.to_string());
        }
    }
    let warning =
        (!bad.is_empty()).then(|| format!("{name}: ignored non-text replacement for {}.", bad.join(", ")));
    (table, warning)
}

/// Whole-utterance match only: the entire normalized transcript must equal a
/// trigger.
pub fn matching<'a>(table: &'a HashMap<String, String>, transcript: &str) -> Option<&'a str> {
    table.get(&normalize(transcript)).map(String::as_str)
}

/// First run: a commented file with no live snippet in it.
pub fn ensure_example(path: &Path) {
    if path.exists() {
        return;
    }
    let example = json!({
        "_comment": "Cadent snippets. When a whole dictation exactly matches a trigger phrase below (ignoring case and punctuation), the replacement text is inserted verbatim instead — no cleanup is applied. Keys starting with an underscore are ignored.",
        "_editing": "Edit this file freely; it is re-read at the start of every dictation. If it becomes invalid JSON, Cadent warns and ignores it.",
    });
    if let Value::Object(map) = example {
        let _ = crate::store::write_atomically(path, &crate::store::to_text(&map));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str, content: Option<&str>) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-snippets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("snippets.json");
        if let Some(content) = content {
            std::fs::write(&path, content).unwrap();
        }
        path
    }

    #[test]
    fn normalizing_lowercases_strips_punctuation_and_collapses_space() {
        for (text, expected) in [
            ("My Email Sig.", "my email sig"),
            ("  Hello,   world!  ", "hello world"),
            ("what's up?", "whats up"),
            ("don’t — stop", "dont stop"),
            ("snake_case «quoted» (x)", "snakecase quoted x"),
            ("$5 + 3 = 8", "$5 + 3 = 8"),
        ] {
            assert_eq!(normalize(text), expected, "{text:?}");
        }
    }

    #[test]
    fn loading_is_tolerant() {
        let missing = load(&scratch("missing", None));
        assert!(missing.0.is_empty() && missing.1.is_none());

        let (table, warning) = load(&scratch(
            "ok",
            Some(r#"{"_comment": "x", "My Email Sig.": "Best,\nMike", "hi": "Hello!"}"#),
        ));
        assert_eq!(table.len(), 2);
        assert_eq!(table["my email sig"], "Best,\nMike");
        assert!(warning.is_none());

        let (table, warning) = load(&scratch("broken", Some("{not json")));
        assert!(table.is_empty());
        assert!(warning.unwrap().contains("snippets.json"));

        let (table, warning) = load(&scratch("list", Some(r#"["a", "b"]"#)));
        assert!(table.is_empty() && warning.is_some());

        let (table, warning) = load(&scratch("mixed", Some(r#"{"good": "text", "bad": 42}"#)));
        assert_eq!(table.len(), 1);
        assert!(warning.unwrap().contains("bad"));
    }

    #[test]
    fn only_a_whole_utterance_matches() {
        let table = HashMap::from([("my email sig".to_string(), "Best,\nMike".to_string())]);
        assert_eq!(matching(&table, "My email sig."), Some("Best,\nMike"));
        assert_eq!(matching(&table, "my EMAIL sig!"), Some("Best,\nMike"));
        assert_eq!(matching(&table, "insert my email sig here"), None);
        assert_eq!(matching(&table, "my email"), None);
    }

    #[test]
    fn the_seeded_file_is_commented_holds_no_snippet_and_is_never_overwritten() {
        let path = scratch("seed", None);
        ensure_example(&path);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"_comment\": \"Cadent snippets."));
        let (table, warning) = load(&path);
        assert!(table.is_empty() && warning.is_none());

        let mine = scratch("mine", Some(r#"{"mine": "kept"}"#));
        ensure_example(&mine);
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), r#"{"mine": "kept"}"#);
    }
}
