//! Bringing a person's settings, words and history over from another Cadent
//! data folder, when they ask and only then.
//!
//! Nothing in the app calls this by itself. It runs from `cadent-speech
//! bring-over --from FOLDER`, which lists what it would do and changes
//! nothing until `--apply` is added.
//!
//! The folder it reads from is opened for reading and left as it was: no
//! file in it is written, renamed or locked for longer than a copy takes.
//! In the folder it writes to, every file it replaces is first copied beside
//! itself under a name ending in the time, so the action can be undone by
//! hand.
//!
//! What it brings, and what it leaves:
//!
//! - `config.json`: every key, laid over what is there, so the learned
//!   overrides come with it. Three keys keep the value this folder already
//!   has: `autostart`, because bringing a `true` over would register this app
//!   to start at login without anyone having asked; `paused`; and
//!   `setup_complete`, because this app's speech model is a different file
//!   and the first-run steps are what fetch it. A cleanup model path that
//!   points into the old folder is pointed at the same place in this one.
//! - `vocabulary.json` and `snippets.json`: the old file replaces this one.
//! - `history.db`: the old rows are added to the ones here. A row already
//!   here, by its time and its text, is not added twice, so running the
//!   action again adds only what is new.
//! - `models/llm/*.gguf`: copied, unless a file of that name and size is
//!   here already. The speech models are not brought: today's app keeps them
//!   in formats this engine does not read.

use crate::history::History;
use crate::store;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Settings,
    Vocabulary,
    Snippets,
    History,
    Models,
}

pub const ALL: [Part; 5] = [
    Part::Settings,
    Part::Vocabulary,
    Part::Snippets,
    Part::History,
    Part::Models,
];

/// The keys of `config.json` that describe this install and not the person.
pub const KEPT: [&str; 3] = ["autostart", "paused", "setup_complete"];

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Settings => "settings",
            Part::Vocabulary => "vocabulary",
            Part::Snippets => "snippets",
            Part::History => "history",
            Part::Models => "models",
        }
    }

    pub fn named(name: &str) -> Option<Part> {
        ALL.into_iter().find(|part| part.name() == name)
    }

    fn file(self) -> &'static str {
        match self {
            Part::Settings => "config.json",
            Part::Vocabulary => "vocabulary.json",
            Part::Snippets => "snippets.json",
            Part::History => "history.db",
            Part::Models => "models/llm",
        }
    }
}

/// One part as it is in the folder to bring from.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub part: Part,
    pub what: String,
    pub bytes: u64,
}

/// One part after it was brought.
#[derive(Debug, Clone, PartialEq)]
pub struct Brought {
    pub part: Part,
    pub what: String,
    /// The copy of the file that was replaced.
    pub kept: Option<PathBuf>,
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn cleanup_models(from: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(from.join(Part::Models.file()))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")))
        .collect();
    files.sort();
    files
}

fn read_only(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())
}

fn object(path: &Path) -> Option<serde_json::Map<String, Value>> {
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).ok()?)
        .ok()?
        .as_object()
        .cloned()
}

/// What is in `from` that could be brought. Reads only.
pub fn survey(from: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    for part in ALL {
        let path = from.join(part.file());
        let what = match part {
            Part::Models => {
                let files = cleanup_models(from);
                if files.is_empty() {
                    continue;
                }
                let bytes = files.iter().map(|file| size(file)).sum();
                found.push(Found {
                    part,
                    what: count(files.len(), "cleanup model", "cleanup models"),
                    bytes,
                });
                continue;
            }
            _ if !path.is_file() => continue,
            Part::Settings => match object(&path) {
                Some(raw) => {
                    let overrides = raw
                        .get("app_overrides")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len);
                    format!(
                        "{}, {}",
                        count(raw.len(), "setting", "settings"),
                        count(overrides, "app override", "app overrides")
                    )
                }
                None => "not readable as settings; it would be left".into(),
            },
            Part::Vocabulary => match object(&path) {
                Some(raw) => count(
                    raw.get("terms").and_then(Value::as_array).map_or(0, Vec::len),
                    "term",
                    "terms",
                ),
                None => "not readable; it would be brought as it is".into(),
            },
            Part::Snippets => match object(&path) {
                Some(raw) => count(
                    raw.keys().filter(|key| !key.starts_with('_')).count(),
                    "snippet",
                    "snippets",
                ),
                None => "not readable; it would be brought as it is".into(),
            },
            Part::History => match read_only(&path).and_then(|conn| {
                conn.query_row("SELECT COUNT(*) FROM dictations", [], |row| row.get::<_, i64>(0))
                    .map_err(|e| e.to_string())
            }) {
                Ok(rows) => count(rows as usize, "dictation", "dictations"),
                Err(e) => format!("not readable ({e}); it would be left"),
            },
        };
        found.push(Found {
            part,
            what,
            bytes: size(&path),
        });
    }
    found
}

fn same_folder(from: &Path, to: &Path) -> bool {
    match (from.canonicalize(), to.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => from == to,
    }
}

/// Copy `path` beside itself under a name ending in `stamp`, if it is there.
fn keep(path: &Path, stamp: &str) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".before-bring-over-{stamp}"));
    let kept = path.with_file_name(name);
    std::fs::copy(path, &kept).map_err(|e| format!("{} could not be kept: {e}", path.display()))?;
    Ok(Some(kept))
}

fn settings(from: &Path, to: &Path, stamp: &str) -> Result<Brought, String> {
    let old = object(&from.join("config.json")).ok_or("the old config.json is not readable as settings")?;
    let path = to.join("config.json");
    let mut merged =
        store::read_raw(&path).ok_or("this folder's config.json is not readable, so it was left")?;
    let kept = keep(&path, stamp)?;
    let mut brought = 0;
    for (key, value) in old {
        if KEPT.contains(&key.as_str()) {
            continue;
        }
        let value = match (key.as_str(), value.as_str()) {
            ("llm_model_path", Some(model)) => match Path::new(model).strip_prefix(from) {
                Ok(inside) => Value::String(to.join(inside).to_string_lossy().into_owned()),
                Err(_) => value,
            },
            _ => value,
        };
        merged.insert(key, value);
        brought += 1;
    }
    store::write_atomically(&path, &store::to_text(&merged)).map_err(|e| e.to_string())?;
    Ok(Brought {
        part: Part::Settings,
        what: format!(
            "{} brought; {} kept as they were",
            count(brought, "setting", "settings"),
            KEPT.join(", ")
        ),
        kept,
    })
}

fn whole_file(part: Part, from: &Path, to: &Path, stamp: &str) -> Result<Brought, String> {
    let path = to.join(part.file());
    let kept = keep(&path, stamp)?;
    let text = std::fs::read_to_string(from.join(part.file())).map_err(|e| e.to_string())?;
    store::write_atomically(&path, &text).map_err(|e| e.to_string())?;
    Ok(Brought {
        part,
        what: "replaced with the old file".into(),
        kept,
    })
}

fn history(from: &Path, to: &Path, stamp: &str) -> Result<Brought, String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let snapshot = to.join(format!("history.bring-over-{stamp}.db"));
    let _ = std::fs::remove_file(&snapshot);
    let path = snapshot.to_string_lossy().into_owned();
    let merged = (|| {
        read_only(&from.join("history.db"))?
            .execute("VACUUM INTO ?1", [&path])
            .map_err(|e| e.to_string())?;
        drop(History::open(&to.join("history.db"))?);
        let conn = Connection::open(to.join("history.db")).map_err(|e| e.to_string())?;
        conn.execute("ATTACH DATABASE ?1 AS old", [&path])
            .map_err(|e| e.to_string())?;
        let has_outcome = conn
            .prepare("SELECT name FROM pragma_table_info('dictations', 'old')")
            .and_then(|mut columns| {
                let names = columns.query_map([], |row| row.get::<_, String>(0))?;
                Ok(names.flatten().any(|name| name == "outcome"))
            })
            .map_err(|e| e.to_string())?;
        let added = conn
            .execute(
                &format!(
                    "INSERT INTO main.dictations (ts, raw_text, cleaned_text, duration_s, app_name, mode, outcome) \
                     SELECT o.ts, o.raw_text, o.cleaned_text, o.duration_s, o.app_name, o.mode, {} \
                     FROM old.dictations o WHERE NOT EXISTS \
                     (SELECT 1 FROM main.dictations d WHERE d.ts = o.ts AND d.raw_text = o.raw_text) \
                     ORDER BY o.ts",
                    if has_outcome { "o.outcome" } else { "NULL" }
                ),
                [],
            )
            .map_err(|e| e.to_string());
        let _ = conn.execute("DETACH DATABASE old", []);
        added
    })();
    let _ = std::fs::remove_file(&snapshot);
    Ok(Brought {
        part: Part::History,
        what: format!("{} added", count(merged?, "dictation", "dictations")),
        kept: None,
    })
}

fn models(from: &Path, to: &Path) -> Result<Brought, String> {
    let folder = to.join(Part::Models.file());
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let (mut copied, mut here) = (0, 0);
    for file in cleanup_models(from) {
        let name = file.file_name().unwrap_or_default();
        let destination = folder.join(name);
        if destination.is_file() && size(&destination) == size(&file) {
            here += 1;
            continue;
        }
        let mut partial = name.to_os_string();
        partial.push(".bringing");
        let partial = folder.join(partial);
        std::fs::copy(&file, &partial)
            .and_then(|_| std::fs::rename(&partial, &destination))
            .map_err(|e| {
                let _ = std::fs::remove_file(&partial);
                format!("{} could not be copied: {e}", file.display())
            })?;
        copied += 1;
    }
    Ok(Brought {
        part: Part::Models,
        what: format!(
            "{} copied, {here} already here",
            count(copied, "cleanup model", "cleanup models")
        ),
        kept: None,
    })
}

/// Bring `parts` from `from` into `to`. A part that is not in `from` is
/// skipped; a part that fails says why and the rest still run. `stamp` goes
/// into the name of every file kept from before.
pub fn bring(
    from: &Path,
    to: &Path,
    parts: &[Part],
    stamp: &str,
) -> Result<Vec<Result<Brought, String>>, String> {
    if same_folder(from, to) {
        return Err("the folder to bring from is this app's own data folder".into());
    }
    let present: Vec<Part> = survey(from).into_iter().map(|found| found.part).collect();
    Ok(parts
        .iter()
        .filter(|part| present.contains(part))
        .map(|&part| {
            match part {
                Part::Settings => settings(from, to, stamp),
                Part::Vocabulary | Part::Snippets => whole_file(part, from, to, stamp),
                Part::History => history(from, to, stamp),
                Part::Models => models(from, to),
            }
            .map_err(|e| format!("{}: {e}", part.name()))
        })
        .collect())
}

const USAGE: &str = "usage: cadent-speech bring-over --from FOLDER [--to FOLDER] \
[--only settings,vocabulary,snippets,history,models] [--apply]
Lists what FOLDER holds and what would be brought into this app's data folder.
Nothing is changed until --apply is given. Quit Cadent before applying.";

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

pub fn run(args: &[String]) -> i32 {
    let value = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
    };
    let Some(from) = value("--from").map(PathBuf::from) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let to = value("--to")
        .map(PathBuf::from)
        .unwrap_or_else(crate::config::data_dir);
    let parts: Vec<Part> = match value("--only") {
        Some(names) => {
            let named: Vec<Option<Part>> = names.split(',').map(Part::named).collect();
            if named.contains(&None) {
                eprintln!("{USAGE}");
                return 2;
            }
            named.into_iter().flatten().collect()
        }
        None => ALL.to_vec(),
    };
    if same_folder(&from, &to) {
        eprintln!(
            "{} is this app's own data folder; there is nothing to bring.",
            from.display()
        );
        return 1;
    }
    let found: Vec<Found> = survey(&from)
        .into_iter()
        .filter(|found| parts.contains(&found.part))
        .collect();
    println!("from  {}\ninto  {}", from.display(), to.display());
    if found.is_empty() {
        println!("Nothing of Cadent's was found there.");
        return 1;
    }
    for item in &found {
        println!(
            "  {:<11} {} ({})",
            item.part.name(),
            item.what,
            megabytes(item.bytes)
        );
    }
    if !args.iter().any(|arg| arg == "--apply") {
        println!("Nothing was changed. Add --apply to bring these over.");
        return 0;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        .to_string();
    let mut failed = false;
    for outcome in bring(&from, &to, &parts, &stamp).unwrap_or_default() {
        match outcome {
            Ok(brought) => {
                println!("  {:<11} {}", brought.part.name(), brought.what);
                if let Some(kept) = brought.kept {
                    println!("  {:<11} what was here is kept as {}", "", kept.display());
                }
            }
            Err(e) => {
                failed = true;
                eprintln!("  {e}");
            }
        }
    }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Folders {
        root: PathBuf,
        from: PathBuf,
        to: PathBuf,
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn folders(name: &str) -> Folders {
        let root = std::env::temp_dir().join(format!("cadent-bring-over-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(from.join("models/llm")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        Folders { root, from, to }
    }

    fn write(path: &Path, value: Value) {
        std::fs::write(path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    }

    fn rows(path: &Path) -> Vec<(f64, String, Option<String>)> {
        let conn = Connection::open(path).unwrap();
        let mut query = conn
            .prepare("SELECT ts, raw_text, outcome FROM dictations ORDER BY ts")
            .unwrap();
        let rows = query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn everything_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        let mut pending = vec![folder.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                if entry.path().is_dir() {
                    pending.push(entry.path());
                } else {
                    files.push((entry.path(), std::fs::read(entry.path()).unwrap()));
                }
            }
        }
        files.sort();
        files
    }

    fn an_old_folder(f: &Folders) {
        write(
            &f.from.join("config.json"),
            json!({
                "hotkey": "<ctrl>+<alt>+d",
                "autostart": true,
                "paused": true,
                "setup_complete": true,
                "llm_model_path": f.from.join("models/llm/small.gguf").to_string_lossy(),
                "app_overrides": [{"process": "code.exe", "strategy": "clipboard", "learned": true}],
                "a_key_this_app_does_not_know": 7,
            }),
        );
        write(
            &f.from.join("vocabulary.json"),
            json!({"terms": ["Kubernetes", "Allison"]}),
        );
        write(
            &f.from.join("snippets.json"),
            json!({"_comment": "x", "my sig": "Best,\nMike"}),
        );
        std::fs::write(f.from.join("models/llm/small.gguf"), b"GGUF-old").unwrap();
        let old = Connection::open(f.from.join("history.db")).unwrap();
        old.execute_batch(
            "CREATE TABLE dictations (id INTEGER PRIMARY KEY AUTOINCREMENT, ts REAL NOT NULL, \
             raw_text TEXT NOT NULL, cleaned_text TEXT, duration_s REAL, app_name TEXT, mode TEXT); \
             INSERT INTO dictations (ts, raw_text, mode) VALUES (10.0, 'first', 'raw'), (20.0, 'second', 'raw');",
        )
        .unwrap();
    }

    #[test]
    fn the_survey_says_what_is_there_and_an_empty_folder_holds_nothing() {
        let f = folders("survey");
        assert!(survey(&f.from).is_empty());
        an_old_folder(&f);
        let found: Vec<(Part, String)> = survey(&f.from).into_iter().map(|x| (x.part, x.what)).collect();
        assert_eq!(
            found,
            [
                (Part::Settings, "7 settings, 1 app override".to_string()),
                (Part::Vocabulary, "2 terms".to_string()),
                (Part::Snippets, "1 snippet".to_string()),
                (Part::History, "2 dictations".to_string()),
                (Part::Models, "1 cleanup model".to_string()),
            ]
        );
    }

    #[test]
    fn everything_comes_over_and_the_old_folder_is_left_byte_for_byte() {
        let f = folders("all");
        an_old_folder(&f);
        write(
            &f.to.join("config.json"),
            json!({"hotkey": "<ctrl>+<cmd>", "autostart": false, "theme": "dark"}),
        );
        write(&f.to.join("vocabulary.json"), json!({"terms": ["Example"]}));
        let here = History::open(&f.to.join("history.db")).unwrap();
        here.add("already here", 1.0, "x.exe", "raw").unwrap();
        drop(here);
        let before = everything_in(&f.from);

        let outcomes = bring(&f.from, &f.to, &ALL, "T").unwrap();
        assert!(outcomes.iter().all(Result::is_ok), "{outcomes:?}");
        assert_eq!(everything_in(&f.from), before);

        let config = store::read_raw(&f.to.join("config.json")).unwrap();
        assert_eq!(config["hotkey"], "<ctrl>+<alt>+d");
        assert_eq!(config["autostart"], false);
        assert!(!config.contains_key("paused") && !config.contains_key("setup_complete"));
        assert_eq!(config["theme"], "dark");
        assert_eq!(config["a_key_this_app_does_not_know"], 7);
        assert_eq!(config["app_overrides"][0]["process"], "code.exe");
        assert_eq!(
            Path::new(config["llm_model_path"].as_str().unwrap()),
            f.to.join("models/llm/small.gguf")
        );
        assert_eq!(
            std::fs::read(f.to.join("models/llm/small.gguf")).unwrap(),
            b"GGUF-old"
        );

        let kept = std::fs::read_to_string(f.to.join("config.json.before-bring-over-T")).unwrap();
        assert!(kept.contains("<ctrl>+<cmd>"));
        assert!(
            std::fs::read_to_string(f.to.join("vocabulary.json.before-bring-over-T"))
                .unwrap()
                .contains("Example")
        );
        assert!(std::fs::read_to_string(f.to.join("vocabulary.json"))
            .unwrap()
            .contains("Kubernetes"));
        assert!(!f.to.join("snippets.json.before-bring-over-T").exists());

        let texts: Vec<String> = rows(&f.to.join("history.db"))
            .into_iter()
            .map(|row| row.1)
            .collect();
        assert_eq!(texts, ["first", "second", "already here"]);
        assert!(!f.to.join("history.bring-over-T.db").exists());
    }

    #[test]
    fn bringing_twice_adds_no_dictation_twice_and_copies_no_model_twice() {
        let f = folders("twice");
        an_old_folder(&f);
        bring(&f.from, &f.to, &ALL, "1").unwrap();
        let again = bring(&f.from, &f.to, &[Part::History, Part::Models], "2").unwrap();
        let said: Vec<String> = again.into_iter().map(|outcome| outcome.unwrap().what).collect();
        assert_eq!(
            said,
            ["0 dictations added", "0 cleanup models copied, 1 already here"]
        );
        assert_eq!(rows(&f.to.join("history.db")).len(), 2);
    }

    #[test]
    fn only_the_parts_asked_for_are_touched() {
        let f = folders("only");
        an_old_folder(&f);
        bring(&f.from, &f.to, &[Part::Vocabulary], "T").unwrap();
        let names: Vec<_> = everything_in(&f.to).into_iter().map(|file| file.0).collect();
        assert_eq!(names, [f.to.join("vocabulary.json")]);
    }

    #[test]
    fn a_folder_is_never_brought_into_itself() {
        let f = folders("self");
        an_old_folder(&f);
        let before = everything_in(&f.from);
        assert!(bring(&f.from, &f.from, &ALL, "T").is_err());
        assert_eq!(everything_in(&f.from), before);
    }

    #[test]
    fn a_part_that_cannot_be_read_says_so_and_the_rest_still_come() {
        let f = folders("broken");
        an_old_folder(&f);
        std::fs::write(f.from.join("config.json"), "{not json").unwrap();
        std::fs::write(f.from.join("history.db"), "not a database").unwrap();
        let outcomes = bring(&f.from, &f.to, &ALL, "T").unwrap();
        let failed: Vec<&str> = outcomes
            .iter()
            .filter_map(|outcome| outcome.as_ref().err())
            .map(|e| e.split(':').next().unwrap())
            .collect();
        assert_eq!(failed, ["settings", "history"]);
        assert!(!f.to.join("config.json").exists());
        assert!(f.to.join("vocabulary.json").exists() && f.to.join("models/llm/small.gguf").exists());
        assert!(!f.to.join("history.bring-over-T.db").exists());
    }
}
