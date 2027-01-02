//! One dictation, start to finish: transcribe, persist, snippets, vocabulary,
//! cleanup, insert, report. `cadent/pipeline.py`, ported.
//!
//! The raw transcript is written to history before anything can touch it. A
//! whole-utterance snippet inserts its replacement verbatim and skips both
//! correction and cleanup. Otherwise the vocabulary corrects the text either
//! way, and with cleanup on the cleaner then gets its chance.

use crate::cleanup::Cleaner;
use crate::history::History;
use crate::inject::{InjectionResult, Injector, Outcome as Inserted};
use crate::speech::{SpeechEngine, SAMPLE_RATE};
use crate::{snippets, vocabulary};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Empty,
    NotReady,
    Inserted,
    Fallback,
    NotifyOnly,
    Failed,
}

impl Outcome {
    /// The word today's app stores in `history.db`.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Empty => "empty",
            Outcome::NotReady => "not-ready",
            Outcome::Inserted => "inserted",
            Outcome::Fallback => "fallback",
            Outcome::NotifyOnly => "notify-only",
            Outcome::Failed => "failed",
        }
    }
}

impl From<Inserted> for Outcome {
    fn from(outcome: Inserted) -> Outcome {
        match outcome {
            Inserted::Inserted => Outcome::Inserted,
            Inserted::Fallback => Outcome::Fallback,
            Inserted::NotifyOnly => Outcome::NotifyOnly,
            Inserted::Failed => Outcome::Failed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub text: String,
    pub outcome: Outcome,
    pub on_clipboard: bool,
    pub detail: String,
    pub snippet_expanded: bool,
    pub stt_crashed: bool,
    pub app_name: String,
    pub typing_failed: bool,
    pub notices: Vec<String>,
    pub audio: Duration,
    pub speech: Duration,
    pub cleanup: Option<Duration>,
    pub insertion: Duration,
    /// When the text was ready to insert.
    pub text_ready: Option<Instant>,
}

impl Report {
    fn of(outcome: Outcome, detail: &str) -> Report {
        Report {
            text: String::new(),
            outcome,
            on_clipboard: false,
            detail: detail.to_string(),
            snippet_expanded: false,
            stt_crashed: false,
            app_name: String::new(),
            typing_failed: false,
            notices: Vec::new(),
            audio: Duration::ZERO,
            speech: Duration::ZERO,
            cleanup: None,
            insertion: Duration::ZERO,
            text_ready: None,
        }
    }
}

/// Where text goes. The injector is the only one outside tests.
pub trait Inserter: Send + Sync {
    fn focused_app_name(&self) -> String;
    fn insert(&self, text: &str, app_name: &str) -> InjectionResult;
}

impl Inserter for Injector {
    fn focused_app_name(&self) -> String {
        Injector::focused_app_name(self)
    }

    fn insert(&self, text: &str, app_name: &str) -> InjectionResult {
        Injector::insert(self, text, app_name)
    }
}

pub struct Pipeline {
    pub engine: Arc<dyn SpeechEngine>,
    pub inserter: Arc<dyn Inserter>,
    /// `None` when history is switched off.
    pub history: Option<History>,
    pub snippets_path: Option<PathBuf>,
    pub vocab_path: Option<PathBuf>,
    pub vocab_threshold: f64,
    pub vocab_threshold_short: f64,
    pub cleaner: Option<Arc<dyn Cleaner>>,
}

impl Pipeline {
    /// The key has gone down: get ready for what follows letting go of it.
    pub fn prepare(&self) {
        if let Some(history) = &self.history {
            history.warm();
        }
    }

    /// The dictation is over, however it ended: let go of what `prepare` took.
    pub fn rest(&self) {
        if let Some(history) = &self.history {
            history.rest();
        }
    }

    /// `cleanup` is whether cleanup is on for this dictation; `on_cleanup`
    /// is called when the work passes from speech to cleanup.
    pub fn process(&self, audio: &[f32], cleanup: bool, on_cleanup: &dyn Fn()) -> Report {
        if audio.is_empty() {
            return Report::of(Outcome::Empty, "");
        }
        let audio_length = Duration::from_secs_f64(audio.len() as f64 / SAMPLE_RATE as f64);
        let mut notices = Vec::new();
        let terms = self.vocabulary(&mut notices);

        let started = Instant::now();
        let raw = match self.engine.transcribe(audio, &vocabulary::hint(&terms)) {
            Ok(raw) => raw,
            Err(error) => {
                return Report {
                    stt_crashed: true,
                    audio: audio_length,
                    ..Report::of(Outcome::Failed, &error)
                }
            }
        };
        let speech = started.elapsed();
        if raw.is_empty() {
            return Report {
                audio: audio_length,
                speech,
                notices,
                ..Report::of(Outcome::Empty, "")
            };
        }

        let app_name = self.inserter.focused_app_name();
        let row = self.history.as_ref().and_then(|history| {
            let mode = if cleanup { "flow" } else { "raw" };
            history
                .add(&raw, audio_length.as_secs_f64(), &app_name, mode)
                .map_err(|e| crate::warn!("history: {e}"))
                .ok()
        });

        let (mut text, expanded) = self.expand_snippet(&raw, &mut notices);
        let mut cleaning = None;
        if !expanded {
            if !terms.is_empty() {
                text = vocabulary::correct(&text, &terms, self.vocab_threshold, self.vocab_threshold_short);
            }
            if let (true, Some(cleaner)) = (cleanup, &self.cleaner) {
                on_cleanup();
                let lap = Instant::now();
                text = cleaner.clean(&text);
                cleaning = Some(lap.elapsed());
            }
        }
        if let (Some(history), Some(row), true) = (&self.history, row, text != raw) {
            let _ = history.set_cleaned(row, &text);
        }

        let lap = Instant::now();
        let result = self.inserter.insert(&text, &app_name);
        let insertion = lap.elapsed();
        let outcome = Outcome::from(result.outcome);
        if let (Some(history), Some(row)) = (&self.history, row) {
            let _ = history.set_outcome(row, outcome.as_str());
        }
        Report {
            text,
            outcome,
            on_clipboard: result.on_clipboard,
            detail: result.detail,
            snippet_expanded: expanded,
            stt_crashed: false,
            app_name,
            typing_failed: result.typing_failed,
            notices,
            audio: audio_length,
            speech,
            cleanup: cleaning,
            insertion,
            text_ready: Some(lap),
        }
    }

    fn vocabulary(&self, notices: &mut Vec<String>) -> Vec<vocabulary::Term> {
        let Some(path) = &self.vocab_path else {
            return Vec::new();
        };
        let (terms, warning) = vocabulary::load(path);
        notices.extend(warning);
        terms
    }

    fn expand_snippet(&self, raw: &str, notices: &mut Vec<String>) -> (String, bool) {
        let Some(path) = &self.snippets_path else {
            return (raw.to_string(), false);
        };
        let (table, warning) = snippets::load(path);
        notices.extend(warning);
        match snippets::matching(&table, raw) {
            Some(replacement) => (replacement.to_string(), true),
            None => (raw.to_string(), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::Landed;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    struct Engine {
        says: Result<String, String>,
        hints: Mutex<Vec<Vec<String>>>,
    }

    impl SpeechEngine for Engine {
        fn prepare(&self) {}

        fn transcribe(&self, _pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
            self.hints.lock().unwrap().push(vocabulary.to_vec());
            self.says.clone()
        }

        fn landed(&self) -> Option<Landed> {
            None
        }

        fn release(&self) {}
    }

    struct Sink {
        result: InjectionResult,
        inserted: Mutex<Vec<String>>,
        history_at_insert: Mutex<Vec<(String, Option<String>, String)>>,
        db: Option<PathBuf>,
    }

    fn stored(db: &std::path::Path) -> Vec<(String, Option<String>, String)> {
        let conn = rusqlite::Connection::open(db).unwrap();
        let mut statement = conn
            .prepare("SELECT raw_text, cleaned_text, mode || ':' || outcome FROM dictations ORDER BY id")
            .unwrap();
        let rows = statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        rows.map(Result::unwrap).collect()
    }

    impl Inserter for Sink {
        fn focused_app_name(&self) -> String {
            "notepad.exe".into()
        }

        fn insert(&self, text: &str, _app: &str) -> InjectionResult {
            self.inserted.lock().unwrap().push(text.to_string());
            if let Some(db) = &self.db {
                *self.history_at_insert.lock().unwrap() = stored(db);
            }
            self.result.clone()
        }
    }

    struct Polisher {
        calls: AtomicUsize,
    }

    impl Cleaner for Polisher {
        fn clean(&self, raw: &str) -> String {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if raw.contains("um") {
                raw.replace("um ", "")
            } else {
                raw.to_string()
            }
        }
    }

    struct Rig {
        dir: PathBuf,
        pipeline: Pipeline,
        sink: Arc<Sink>,
        engine: Arc<Engine>,
        polisher: Arc<Polisher>,
    }

    fn rig(name: &str, says: Result<&str, &str>, outcome: Inserted, history: bool) -> Rig {
        let dir = std::env::temp_dir().join(format!("cadent-pipeline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("history.db");
        let engine = Arc::new(Engine {
            says: says.map(str::to_string).map_err(str::to_string),
            hints: Mutex::default(),
        });
        let sink = Arc::new(Sink {
            result: InjectionResult {
                outcome,
                on_clipboard: outcome == Inserted::Failed,
                detail: String::new(),
                typing_failed: outcome == Inserted::Fallback,
            },
            inserted: Mutex::default(),
            history_at_insert: Mutex::default(),
            db: history.then(|| db.clone()),
        });
        let polisher = Arc::new(Polisher {
            calls: AtomicUsize::new(0),
        });
        let pipeline = Pipeline {
            engine: engine.clone(),
            inserter: sink.clone(),
            history: history.then(|| History::open(&db).unwrap()),
            snippets_path: Some(dir.join("snippets.json")),
            vocab_path: Some(dir.join("vocabulary.json")),
            vocab_threshold: vocabulary::THRESHOLD,
            vocab_threshold_short: vocabulary::THRESHOLD_SHORT,
            cleaner: Some(polisher.clone()),
        };
        Rig {
            dir,
            pipeline,
            sink,
            engine,
            polisher,
        }
    }

    static AUDIO: [f32; 16_000] = [0.1; 16_000];

    #[test]
    fn nothing_heard_inserts_nothing_and_records_nothing() {
        for (audio, says) in [(&AUDIO[..0], "hello"), (&AUDIO[..], "")] {
            let rig = rig("empty", Ok(says), Inserted::Inserted, true);
            let report = rig.pipeline.process(audio, false, &|| {});
            assert_eq!(report.outcome, Outcome::Empty);
            assert!(rig.sink.inserted.lock().unwrap().is_empty());
            assert!(stored(&rig.dir.join("history.db")).is_empty());
        }
    }

    #[test]
    fn the_raw_transcript_is_in_history_before_it_is_inserted() {
        let rig = rig("order", Ok("hello world"), Inserted::Inserted, true);
        let report = rig.pipeline.process(&AUDIO, false, &|| {});
        assert_eq!(
            (report.text.as_str(), report.outcome),
            ("hello world", Outcome::Inserted)
        );
        assert_eq!(report.app_name, "notepad.exe");
        assert_eq!(
            *rig.sink.history_at_insert.lock().unwrap(),
            vec![("hello world".to_string(), None, "raw:pending".to_string())]
        );
        assert_eq!(
            stored(&rig.dir.join("history.db")),
            vec![("hello world".to_string(), None, "raw:inserted".to_string())]
        );
    }

    #[test]
    fn every_insertion_outcome_is_recorded_and_reported() {
        for (outcome, word, learning) in [
            (Inserted::Fallback, "fallback", true),
            (Inserted::NotifyOnly, "notify-only", false),
            (Inserted::Failed, "failed", false),
            (Inserted::Inserted, "inserted", false),
        ] {
            let rig = rig(word, Ok("hello"), outcome, true);
            let report = rig.pipeline.process(&AUDIO, false, &|| {});
            assert_eq!(report.outcome.as_str(), word);
            assert_eq!(report.typing_failed, learning);
            assert_eq!(stored(&rig.dir.join("history.db"))[0].2, format!("raw:{word}"));
        }
    }

    #[test]
    fn a_speech_failure_is_reported_as_one_and_touches_nothing() {
        let rig = rig("crash", Err("the worker is gone"), Inserted::Inserted, true);
        let report = rig.pipeline.process(&AUDIO, true, &|| {});
        assert!(report.stt_crashed);
        assert_eq!(
            (report.outcome, report.detail.as_str()),
            (Outcome::Failed, "the worker is gone")
        );
        assert!(rig.sink.inserted.lock().unwrap().is_empty());
        assert!(stored(&rig.dir.join("history.db")).is_empty());
    }

    #[test]
    fn with_history_off_text_is_still_inserted_and_snippets_still_expand() {
        let rig = rig("nohistory", Ok("my sig"), Inserted::Inserted, false);
        std::fs::write(rig.dir.join("snippets.json"), r#"{"My sig.": "Best,\nMike"}"#).unwrap();
        let report = rig.pipeline.process(&AUDIO, false, &|| {});
        assert_eq!(report.text, "Best,\nMike");
        assert!(!rig.dir.join("history.db").exists());
    }

    #[test]
    fn a_snippet_is_inserted_verbatim_and_skips_correction_and_cleanup() {
        let rig = rig("snippet", Ok("um my email sig."), Inserted::Inserted, true);
        std::fs::write(
            rig.dir.join("snippets.json"),
            r#"{"um my email sig": "um kubernetes"}"#,
        )
        .unwrap();
        std::fs::write(rig.dir.join("vocabulary.json"), r#"{"terms": ["Kubernetes"]}"#).unwrap();
        let signalled = AtomicUsize::new(0);
        let report = rig.pipeline.process(&AUDIO, true, &|| {
            signalled.fetch_add(1, Ordering::Relaxed);
        });
        assert!(report.snippet_expanded);
        assert_eq!(report.text, "um kubernetes");
        assert_eq!(rig.polisher.calls.load(Ordering::Relaxed), 0);
        assert_eq!(signalled.load(Ordering::Relaxed), 0);
        assert_eq!(
            stored(&rig.dir.join("history.db")),
            vec![(
                "um my email sig.".to_string(),
                Some("um kubernetes".to_string()),
                "flow:inserted".to_string()
            )]
        );
    }

    #[test]
    fn the_files_are_reread_for_every_dictation_and_a_broken_one_never_blocks() {
        let rig = rig("reread", Ok("ask alison"), Inserted::Inserted, true);
        assert_eq!(rig.pipeline.process(&AUDIO, false, &|| {}).text, "ask alison");
        std::fs::write(rig.dir.join("vocabulary.json"), r#"{"terms": ["Allison"]}"#).unwrap();
        assert_eq!(rig.pipeline.process(&AUDIO, false, &|| {}).text, "ask Allison");
        std::fs::write(
            rig.dir.join("snippets.json"),
            r#"{"ask alison": "Dear Allison,"}"#,
        )
        .unwrap();
        assert_eq!(rig.pipeline.process(&AUDIO, false, &|| {}).text, "Dear Allison,");
        std::fs::write(rig.dir.join("snippets.json"), "{not json").unwrap();
        std::fs::write(rig.dir.join("vocabulary.json"), "{broken").unwrap();
        let report = rig.pipeline.process(&AUDIO, false, &|| {});
        assert_eq!(
            (report.text.as_str(), report.outcome),
            ("ask alison", Outcome::Inserted)
        );
        assert_eq!(report.notices.len(), 2);
        assert!(report.notices[0].contains("vocabulary.json") && report.notices[1].contains("snippets.json"));
    }

    #[test]
    fn the_engine_is_hinted_with_the_terms_and_never_their_aliases() {
        let rig = rig("hint", Ok("hello"), Inserted::Inserted, true);
        rig.pipeline.process(&AUDIO, false, &|| {});
        std::fs::write(
            rig.dir.join("vocabulary.json"),
            r#"{"terms": ["Kubernetes", {"term": "Parakeet", "soundsLike": ["park it"]}]}"#,
        )
        .unwrap();
        rig.pipeline.process(&AUDIO, false, &|| {});
        assert_eq!(
            *rig.engine.hints.lock().unwrap(),
            vec![vec![], vec!["Kubernetes".to_string(), "Parakeet".to_string()]]
        );
    }

    #[test]
    fn cleanup_sees_the_corrected_text_and_history_keeps_the_raw() {
        let rig = rig("cleanup", Ok("um deploy to kubernetes"), Inserted::Inserted, true);
        std::fs::write(rig.dir.join("vocabulary.json"), r#"{"terms": ["Kubernetes"]}"#).unwrap();
        let signalled = AtomicUsize::new(0);
        let on_cleanup = || {
            signalled.fetch_add(1, Ordering::Relaxed);
        };
        let report = rig.pipeline.process(&AUDIO, true, &on_cleanup);
        assert_eq!(report.text, "deploy to Kubernetes");
        assert!(report.cleanup.is_some());
        assert_eq!(signalled.load(Ordering::Relaxed), 1);
        assert_eq!(
            *rig.sink.history_at_insert.lock().unwrap(),
            vec![(
                "um deploy to kubernetes".to_string(),
                Some("deploy to Kubernetes".to_string()),
                "flow:pending".to_string()
            )]
        );

        let raw_mode = rig.pipeline.process(&AUDIO, false, &on_cleanup);
        assert_eq!(raw_mode.text, "um deploy to Kubernetes");
        assert!(raw_mode.cleanup.is_none());
        assert_eq!(rig.polisher.calls.load(Ordering::Relaxed), 1);
        assert_eq!(signalled.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_cleanup_that_changes_nothing_leaves_the_cleaned_column_empty() {
        let rig = rig("noop", Ok("hello world"), Inserted::Inserted, true);
        rig.pipeline.process(&AUDIO, true, &|| {});
        assert_eq!(
            stored(&rig.dir.join("history.db")),
            vec![("hello world".to_string(), None, "flow:inserted".to_string())]
        );
    }
}
