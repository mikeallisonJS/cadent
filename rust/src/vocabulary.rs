//! Custom vocabulary: a hint to the speech model, and a correction pass over
//! what it returns. `cadent/vocabulary.py`, ported.
//!
//! `vocabulary.json` holds `{"terms": [...]}`, each entry a bare string or
//! `{"term": ..., "soundsLike": [...]}`. It is re-read at the start of every
//! dictation; a malformed file warns and acts empty.
//!
//! The correction carries the guarantee. A span is rewritten only when it is
//! an alias, a case-only miss, or both close in spelling and identical in
//! sound: similarity and Metaphone must agree, and a span of three characters
//! or fewer is never rewritten by resemblance. A false rewrite costs more
//! than a missed one.

use crate::metaphone::metaphone;
use crate::snippets::{is_punctuation, normalize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

pub const THRESHOLD: f64 = 0.85;
pub const THRESHOLD_SHORT: f64 = 0.90;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub term: String,
    pub sounds_like: Vec<String>,
}

impl Term {
    pub fn new(term: &str, sounds_like: &[&str]) -> Term {
        Term {
            term: term.to_string(),
            sounds_like: sounds_like.iter().map(|a| a.to_string()).collect(),
        }
    }
}

/// How Python prints a JSON value inside a warning.
fn shown(entry: &Value) -> String {
    match entry {
        Value::String(text) => format!("'{text}'"),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

/// `(terms, warning)`, in file order. A missing file is simply empty.
pub fn load(path: &Path) -> (Vec<Term>, Option<String>) {
    if !path.exists() {
        return (Vec::new(), None);
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let parsed = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(data) = parsed else {
        return (
            Vec::new(),
            Some(format!(
                "{name} is not valid JSON — vocabulary is off for this dictation."
            )),
        );
    };
    let Some(entries) = data.get("terms").and_then(Value::as_array) else {
        return (
            Vec::new(),
            Some(format!(
                "{name} must be an object with a \"terms\" list — vocabulary is off for this dictation."
            )),
        );
    };
    let mut terms = Vec::new();
    let mut bad = Vec::new();
    for entry in entries {
        let named = entry.get("term").and_then(Value::as_str).map(str::trim);
        match (entry.as_str().map(str::trim), named) {
            (Some(term), _) if !term.is_empty() => terms.push(Term::new(term, &[])),
            (None, Some(term)) if !term.is_empty() => {
                let aliases: Vec<&str> = entry
                    .get("soundsLike")
                    .and_then(Value::as_array)
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .filter(|alias| !alias.trim().is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                terms.push(Term::new(term, &aliases));
            }
            _ => bad.push(shown(entry)),
        }
    }
    let warning =
        (!bad.is_empty()).then(|| format!("{name}: ignored malformed entries: {}.", bad.join(", ")));
    (terms, warning)
}

/// The canonical terms, in file order, as the hint the speech model takes.
/// Aliases are left out: biasing toward a known mishearing would do harm.
pub fn hint(terms: &[Term]) -> Vec<String> {
    terms.iter().map(|t| t.term.clone()).collect()
}

/// `rapidfuzz.fuzz.ratio` over characters, as a fraction: twice the longest
/// common subsequence over the two lengths.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut row = vec![0usize; b.len() + 1];
    for x in &a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    2.0 * row[b.len()] as f64 / (a.len() + b.len()) as f64
}

/// Python's `str.casefold`, as far as dictated English needs it.
fn casefold(text: &str) -> String {
    text.to_lowercase().replace('ß', "ss")
}

struct Word {
    start: usize,
    end: usize,
}

/// Whitespace-separated words with the punctuation trimmed off both ends, as
/// byte ranges into `text`.
fn words(text: &str) -> Vec<Word> {
    let mut found = Vec::new();
    let mut run: Option<usize> = None;
    let close = |from: usize, to: usize, found: &mut Vec<Word>| {
        let piece = &text[from..to];
        let core = piece.trim_matches(is_punctuation);
        if !core.is_empty() {
            let start = from + (piece.len() - piece.trim_start_matches(is_punctuation).len());
            found.push(Word {
                start,
                end: start + core.len(),
            });
        }
    };
    for (index, c) in text.char_indices() {
        match (c.is_whitespace(), run) {
            (true, Some(from)) => {
                close(from, index, &mut found);
                run = None;
            }
            (false, None) => run = Some(index),
            _ => {}
        }
    }
    if let Some(from) = run {
        close(from, text.len(), &mut found);
    }
    found
}

struct Prepared<'a> {
    term: &'a Term,
    aliases: HashSet<String>,
    folded: String,
    sound: String,
}

fn match_span(span: &str, prepared: &[Prepared], threshold: f64, threshold_short: f64) -> Option<String> {
    if prepared.iter().any(|p| p.term.term == span) {
        return Some(span.to_string());
    }
    let normal = normalize(span);
    if let Some(p) = prepared.iter().find(|p| p.aliases.contains(&normal)) {
        return Some(p.term.term.clone());
    }
    let folded = casefold(span);
    if let Some(p) = prepared.iter().find(|p| p.folded == folded) {
        return Some(p.term.term.clone());
    }
    let length = span.chars().count();
    if length <= 3 {
        return None;
    }
    let bar = if length == 4 { threshold_short } else { threshold };
    let sound = metaphone(span);
    prepared
        .iter()
        .find(|p| similarity(&folded, &p.folded) >= bar && sound == p.sound)
        .map(|p| p.term.term.clone())
}

/// Fix vocabulary terms the speech model got nearly right. One pass, left to
/// right, longest span first, so a multi-word term beats its fragments; a
/// matched span is consumed and never looked at again.
pub fn correct(text: &str, terms: &[Term], threshold: f64, threshold_short: f64) -> String {
    if terms.is_empty() {
        return text.to_string();
    }
    let prepared: Vec<Prepared> = terms
        .iter()
        .map(|term| Prepared {
            term,
            aliases: term.sounds_like.iter().map(|a| normalize(a)).collect(),
            folded: casefold(&term.term),
            sound: metaphone(&term.term),
        })
        .collect();
    let longest = terms
        .iter()
        .flat_map(|t| std::iter::once(&t.term).chain(&t.sounds_like))
        .map(|phrase| phrase.split_whitespace().count())
        .max()
        .unwrap_or(1)
        .max(1);
    let words = words(text);
    let mut out = String::with_capacity(text.len());
    let mut emitted = 0;
    let mut index = 0;
    while index < words.len() {
        let mut consumed = 0;
        for n in (1..=longest.min(words.len() - index)).rev() {
            let span_words = &words[index..index + n];
            let span = span_words
                .iter()
                .map(|w| &text[w.start..w.end])
                .collect::<Vec<_>>()
                .join(" ");
            if let Some(replacement) = match_span(&span, &prepared, threshold, threshold_short) {
                out.push_str(&text[emitted..span_words[0].start]);
                out.push_str(&replacement);
                emitted = span_words[n - 1].end;
                consumed = n;
                break;
            }
        }
        index += consumed.max(1);
    }
    out.push_str(&text[emitted..]);
    out
}

/// First run: a commented file with no terms in it.
pub fn ensure_example(path: &Path) {
    if path.exists() {
        return;
    }
    let example = json!({
        "_comment": "Cadent vocabulary. Terms listed here are fed to the speech model as a hint and fixed up in the transcript when it comes out close but wrong (casing, fuzzy misspellings). Use soundsLike for consistent mis-hearings: when a dictation contains that exact phrase, it is replaced by the term. Keys starting with an underscore are ignored.",
        "_editing": "Edit this file freely; it is re-read at the start of every dictation. If it becomes invalid JSON, Cadent warns and ignores it.",
        "terms": [],
    });
    if let Value::Object(map) = example {
        let _ = crate::store::write_atomically(path, &crate::store::to_text(&map));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(text: &str, terms: &[Term]) -> String {
        correct(text, terms, THRESHOLD, THRESHOLD_SHORT)
    }

    fn scratch(name: &str, content: Option<&str>) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-vocab-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vocabulary.json");
        if let Some(content) = content {
            std::fs::write(&path, content).unwrap();
        }
        path
    }

    #[test]
    fn loading_is_tolerant() {
        let (terms, warning) = load(&scratch(
            "ok",
            Some(
                r#"{"terms": ["Kubernetes", {"term": "Parakeet", "soundsLike": ["park it", "para keet"]}]}"#,
            ),
        ));
        assert_eq!(
            terms,
            vec![
                Term::new("Kubernetes", &[]),
                Term::new("Parakeet", &["park it", "para keet"])
            ]
        );
        assert!(warning.is_none());

        let missing = load(&scratch("missing", None));
        assert!(missing.0.is_empty() && missing.1.is_none());

        for (name, content) in [("broken", "{broken"), ("list", r#"["Kubernetes"]"#)] {
            let (terms, warning) = load(&scratch(name, Some(content)));
            assert!(terms.is_empty());
            assert!(warning.unwrap().contains("vocabulary.json"));
        }

        let (terms, warning) = load(&scratch(
            "mixed",
            Some(r#"{"terms": ["Kubernetes", 42, {"soundsLike": ["no term"]}, {"term": "Parakeet"}]}"#),
        ));
        assert_eq!(hint(&terms), vec!["Kubernetes", "Parakeet"]);
        assert!(warning
            .unwrap()
            .starts_with("vocabulary.json: ignored malformed entries: 42, "));
    }

    #[test]
    fn the_correction_fixtures() {
        let cases: [(&str, Vec<Term>, &str); 12] = [
            (
                "deploy it to Kubernetes now",
                vec![Term::new("Kubernetes", &[])],
                "deploy it to Kubernetes now",
            ),
            (
                "just Park it, please",
                vec![Term::new("Parakeet", &["park it"])],
                "just Parakeet, please",
            ),
            (
                "deploy to kubernetes.",
                vec![Term::new("Kubernetes", &[])],
                "deploy to Kubernetes.",
            ),
            (
                "we use github actions here",
                vec![Term::new("GitHub Actions", &[])],
                "we use GitHub Actions here",
            ),
            (
                "ask alison about it",
                vec![Term::new("Allison", &[])],
                "ask Allison about it",
            ),
            (
                "open visuel studio please",
                vec![Term::new("Visual Studio", &[])],
                "open Visual Studio please",
            ),
            (
                "Tell kubernetis: scale up.",
                vec![Term::new("Kubernetes", &[])],
                "Tell Kubernetes: scale up.",
            ),
            (
                "the para keet sings",
                vec![
                    Term::new("Parakeet", &["para keet"]),
                    Term::new("Keeton", &["keet"]),
                ],
                "the Parakeet sings",
            ),
            ("hello world", vec![], "hello world"),
            ("push to git now", vec![Term::new("Git", &[])], "push to Git now"),
            ("", vec![Term::new("Git", &[])], ""),
            ("  ...  ", vec![Term::new("Git", &[])], "  ...  "),
        ];
        for (text, terms, expected) in cases {
            assert_eq!(fixed(text, &terms), expected, "{text:?}");
        }
    }

    #[test]
    fn the_false_rewrite_corpus_is_left_alone() {
        for (text, term) in [
            ("we test the code daily", "Tess"),
            ("the colonel arrived early", "kernel"),
            ("get the code from the repo", "Git"),
            ("rest now and ship later", "Rust"),
            ("that costs a lot", "cost"),
            ("a parade of options", "Parakeet"),
        ] {
            assert_eq!(fixed(text, &[Term::new(term, &[])]), text);
        }
    }

    #[test]
    fn the_thresholds_are_tunable() {
        let terms = [Term::new("Allison", &[])];
        assert_eq!(correct("ask alison", &terms, 0.95, THRESHOLD_SHORT), "ask alison");
    }

    #[test]
    fn the_seeded_file_loads_clean_and_is_never_overwritten() {
        let path = scratch("seed", None);
        ensure_example(&path);
        let (terms, warning) = load(&path);
        assert!(terms.is_empty() && warning.is_none());
        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.ends_with("  \"terms\": []\n}\n"));
        ensure_example(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
    }

    /// Vectors written by today's app (`jellyfish` 1.3.0, `rapidfuzz` 3.14.7):
    /// 213 Metaphone codes, 528 similarity ratios and 112 corrected sentences.
    #[test]
    fn it_agrees_with_todays_app() {
        let vectors: Value = serde_json::from_str(include_str!("testdata/vocabulary_parity.json")).unwrap();
        for (word, code) in vectors["metaphone"].as_object().unwrap() {
            assert_eq!(metaphone(word), code.as_str().unwrap(), "metaphone of {word:?}");
        }
        for pair in vectors["ratio"].as_array().unwrap() {
            let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            let ours = 100.0 * similarity(&casefold(a), &casefold(b));
            assert!(
                (ours - pair[2].as_f64().unwrap()).abs() < 1e-9,
                "{a:?} against {b:?}: {ours}"
            );
        }
        let vocabularies: Vec<Vec<Term>> = vectors["vocabularies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|terms| {
                terms
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| Term {
                        term: t[0].as_str().unwrap().to_string(),
                        sounds_like: t[1]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|a| a.as_str().unwrap().to_string())
                            .collect(),
                    })
                    .collect()
            })
            .collect();
        for case in vectors["correct"].as_array().unwrap() {
            let terms = &vocabularies[case[0].as_u64().unwrap() as usize];
            let text = case[1].as_str().unwrap();
            let ours = correct(text, terms, case[3].as_f64().unwrap(), case[4].as_f64().unwrap());
            assert_eq!(ours, case[2].as_str().unwrap(), "{text:?} at {}", case[3]);
        }
    }
}
