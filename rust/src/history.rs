//! Dictation history in SQLite, in the schema today's app reads and writes,
//! so an existing `history.db` carries on in place. `cadent/history.py`,
//! ported.
//!
//! The row is written with the outcome `pending` before anything is inserted,
//! and the outcome recorded after: a crash in between never loses the text.
//! The file is opened for each write and closed again, so nothing of SQLite
//! stays in memory while Cadent is idle.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS dictations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts REAL NOT NULL,
    raw_text TEXT NOT NULL,
    cleaned_text TEXT,
    duration_s REAL,
    app_name TEXT,
    mode TEXT,
    outcome TEXT
);
CREATE INDEX IF NOT EXISTS idx_dictations_ts ON dictations(ts);
";

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

pub struct History {
    path: PathBuf,
}

impl History {
    /// Create the table if it is not there, and bring an older file up to the
    /// current columns.
    pub fn open(path: &Path) -> Result<History, String> {
        let history = History {
            path: path.to_path_buf(),
        };
        let conn = history.connect()?;
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        let has_outcome = conn
            .prepare("PRAGMA table_info(dictations)")
            .and_then(|mut columns| {
                let names = columns.query_map([], |row| row.get::<_, String>(1))?;
                Ok(names.flatten().any(|name| name == "outcome"))
            })
            .map_err(|e| e.to_string())?;
        if !has_outcome {
            conn.execute("ALTER TABLE dictations ADD COLUMN outcome TEXT", [])
                .map_err(|e| e.to_string())?;
        }
        Ok(history)
    }

    fn connect(&self) -> Result<Connection, String> {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        Connection::open(&self.path).map_err(|e| e.to_string())
    }

    /// Record a transcript before it is inserted. `mode` is `flow` when
    /// cleanup is on and `raw` when it is not.
    pub fn add(&self, raw: &str, duration_s: f64, app_name: &str, mode: &str) -> Result<i64, String> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO dictations (ts, raw_text, cleaned_text, duration_s, app_name, mode, outcome) \
             VALUES (?, ?, NULL, ?, ?, ?, 'pending')",
            params![now(), raw, duration_s, app_name, mode],
        )
        .map_err(|e| e.to_string())?;
        Ok(conn.last_insert_rowid())
    }

    /// What was inserted, when a snippet, the vocabulary or cleanup changed it.
    pub fn set_cleaned(&self, row: i64, cleaned: &str) -> Result<(), String> {
        self.connect()?
            .execute(
                "UPDATE dictations SET cleaned_text = ? WHERE id = ?",
                params![cleaned, row],
            )
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub fn set_outcome(&self, row: i64, outcome: &str) -> Result<(), String> {
        self.connect()?
            .execute(
                "UPDATE dictations SET outcome = ? WHERE id = ?",
                params![outcome, row],
            )
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Enforce the retention setting. Zero keeps everything.
    pub fn prune(&self, retention_days: u64) -> Result<(), String> {
        if retention_days == 0 {
            return Ok(());
        }
        let cutoff = now() - retention_days as f64 * 86_400.0;
        self.connect()?
            .execute("DELETE FROM dictations WHERE ts < ?", params![cutoff])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The newest dictations first, at most `limit` of them. A query keeps
    /// the rows whose raw or inserted text contains it.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Entry>, String> {
        let conn = self.connect()?;
        let like = format!("%{query}%");
        let mut statement = conn
            .prepare(
                "SELECT id, ts, raw_text, cleaned_text, duration_s, app_name, mode, outcome FROM dictations \
                 WHERE ?1 = '%%' OR raw_text LIKE ?1 OR cleaned_text LIKE ?1 ORDER BY ts DESC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map(params![like, limit as i64], |row| {
                Ok(Entry {
                    id: row.get(0)?,
                    ts: row.get(1)?,
                    raw_text: row.get(2)?,
                    cleaned_text: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    duration_s: row.get::<_, Option<f64>>(4)?.unwrap_or_default(),
                    app_name: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    mode: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    outcome: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn delete(&self, id: i64) -> Result<(), String> {
        self.connect()?
            .execute("DELETE FROM dictations WHERE id = ?", params![id])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub fn purge(&self) -> Result<(), String> {
        self.connect()?
            .execute("DELETE FROM dictations", [])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Every app a dictation went to, the most recent first, each once.
    pub fn app_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for entry in self.search("", 100).unwrap_or_default() {
            if !entry.app_name.is_empty() && !names.contains(&entry.app_name) {
                names.push(entry.app_name);
            }
        }
        names
    }
}

/// For tests in other crates that need a dictation from long ago.
pub mod testing {
    use super::*;

    /// Move the newest row this many seconds into the past.
    pub fn age_newest(path: &Path, seconds: f64) {
        let conn = Connection::open(path).expect("the history file opens");
        conn.execute(
            "UPDATE dictations SET ts = ts - ? WHERE id = (SELECT MAX(id) FROM dictations)",
            params![seconds],
        )
        .expect("the row is aged");
    }
}

/// One dictation as a window shows it. An empty `cleaned_text` means what
/// was inserted is the raw transcript.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub ts: f64,
    pub raw_text: String,
    pub cleaned_text: String,
    pub duration_s: f64,
    pub app_name: String,
    pub mode: String,
    pub outcome: String,
}

impl Entry {
    /// What went into the app.
    pub fn inserted(&self) -> &str {
        if self.cleaned_text.is_empty() {
            &self.raw_text
        } else {
            &self.cleaned_text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (String, Option<String>, f64, String, String, String);

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("nested").join("history.db")
    }

    fn rows(path: &Path) -> Vec<Row> {
        let conn = Connection::open(path).unwrap();
        let mut statement = conn
            .prepare("SELECT raw_text, cleaned_text, duration_s, app_name, mode, outcome FROM dictations ORDER BY id")
            .unwrap();
        let found = statement
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .unwrap();
        found.map(Result::unwrap).collect()
    }

    #[test]
    fn a_dictation_is_pending_until_its_outcome_is_known() {
        let path = scratch("pending");
        let history = History::open(&path).unwrap();
        let row = history.add("um hello", 1.5, "notepad.exe", "flow").unwrap();
        assert_eq!(
            rows(&path),
            vec![(
                "um hello".into(),
                None,
                1.5,
                "notepad.exe".into(),
                "flow".into(),
                "pending".into()
            )]
        );
        history.set_cleaned(row, "Hello.").unwrap();
        history.set_outcome(row, "inserted").unwrap();
        let stored = rows(&path);
        assert_eq!(stored[0].1.as_deref(), Some("Hello."));
        assert_eq!(stored[0].5, "inserted");
        assert_eq!(history.add("second", 0.5, "unknown", "raw").unwrap(), row + 1);
    }

    #[test]
    fn a_file_from_before_the_outcome_column_is_migrated_in_place() {
        let path = scratch("migrate");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE dictations (id INTEGER PRIMARY KEY AUTOINCREMENT, ts REAL NOT NULL, \
             raw_text TEXT NOT NULL, cleaned_text TEXT, duration_s REAL, app_name TEXT, mode TEXT); \
             INSERT INTO dictations (ts, raw_text, mode) VALUES (1.0, 'kept', 'raw');",
        )
        .unwrap();
        drop(old);
        let history = History::open(&path).unwrap();
        history.add("new", 1.0, "x.exe", "raw").unwrap();
        let conn = Connection::open(&path).unwrap();
        let outcomes: Vec<Option<String>> = conn
            .prepare("SELECT outcome FROM dictations ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(outcomes, vec![None, Some("pending".to_string())]);
    }

    #[test]
    fn pruning_follows_the_retention_setting_and_zero_keeps_everything() {
        let path = scratch("prune");
        let history = History::open(&path).unwrap();
        history.add("today", 1.0, "x.exe", "raw").unwrap();
        Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO dictations (ts, raw_text) VALUES (?, 'a month ago')",
                params![now() - 30.0 * 86_400.0],
            )
            .unwrap();
        let texts = || -> Vec<String> {
            let conn = Connection::open(&path).unwrap();
            let mut statement = conn
                .prepare("SELECT raw_text FROM dictations ORDER BY id")
                .unwrap();
            let found = statement.query_map([], |r| r.get(0)).unwrap();
            found.map(Result::unwrap).collect()
        };
        history.prune(0).unwrap();
        assert_eq!(texts(), vec!["today", "a month ago"]);
        history.prune(7).unwrap();
        assert_eq!(texts(), vec!["today"]);
    }

    #[test]
    fn the_window_reads_newest_first_filters_deletes_and_purges() {
        let path = scratch("search");
        let history = History::open(&path).unwrap();
        let first = history
            .add("the quick brown fox", 1.0, "code.exe", "raw")
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let second = history.add("um hello there", 1.0, "slack.exe", "flow").unwrap();
        history.set_cleaned(second, "Hello there.").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        history.add("fox again", 1.0, "code.exe", "raw").unwrap();

        let all = history.search("", 100).unwrap();
        assert_eq!(
            all.iter().map(|e| e.raw_text.as_str()).collect::<Vec<_>>(),
            vec!["fox again", "um hello there", "the quick brown fox"]
        );
        assert_eq!(all[1].inserted(), "Hello there.");
        assert_eq!(all[2].inserted(), "the quick brown fox");
        assert_eq!(all[1].mode, "flow");
        assert_eq!(history.search("", 2).unwrap().len(), 2);
        assert_eq!(history.search("fox", 100).unwrap().len(), 2);
        assert_eq!(history.search("Hello there.", 100).unwrap()[0].id, second);
        assert_eq!(history.app_names(), vec!["code.exe", "slack.exe"]);

        history.delete(first).unwrap();
        assert_eq!(history.search("fox", 100).unwrap().len(), 1);
        history.purge().unwrap();
        assert!(history.search("", 100).unwrap().is_empty());
    }
}
