//! Bringing a person's settings, words and history over from another Cadent
//! data folder.
//!
//! Two ways in. At its first start the app does it by itself, once, from
//! today's Cadent folder (`first_start`, lower down, with its own rules for
//! what comes and what does not). And `cadent-speech bring-over --from
//! FOLDER` does it on request for a folder given by hand: it lists what it
//! would do and changes nothing until `--apply` is added. What follows
//! describes the command.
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

/// The system whose folders are being talked about. A parameter, and not
/// `cfg!`, so that each system's answer can be tested on any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Windows,
    Mac,
    Linux,
}

impl System {
    pub fn this() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::Mac
        } else {
            System::Linux
        }
    }
}

/// Names a folder to bring from at the first start, in place of today's.
/// For tests: it is the only way a run on a data folder of its own brings
/// anything.
pub const SOURCE_OVERRIDE: &str = "CADENT_BRING_OVER_FROM";
/// Written in this app's folder once the first start has looked, so that it
/// never looks again.
pub const MARKER: &str = "brought-over.json";
const STAGING: &str = ".bringing-over";
/// What Windows shows of a notification's text, less a little.
const NOTICE_ROOM: usize = 250;
const TODAYS_NAME: &str = "Cadent";

/// Where today's Cadent keeps its files on `system`: what `platformdirs`
/// answers for `user_data_dir("Cadent", appauthor=False)`. `var` reads an
/// environment variable as a path, or nothing when it is unset or empty.
pub fn todays_folder(system: System, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let base = match system {
        System::Windows => {
            var("LOCALAPPDATA").or_else(|| Some(var("USERPROFILE")?.join("AppData").join("Local")))?
        }
        System::Mac => var("HOME")?.join("Library").join("Application Support"),
        System::Linux => var("XDG_DATA_HOME")
            .filter(|dir| dir.has_root())
            .or_else(|| Some(var("HOME")?.join(".local").join("share")))?,
    };
    Some(base.join(TODAYS_NAME))
}

/// Variables only a test run or a driven window sets. One of them present
/// means this is not a person's own start.
const TEST_VARIABLES: [&str; 10] = [
    "CADENT_TEST_SIGNALS",
    "CADENT_FAKE_MIC",
    "CADENT_ONLY_APP",
    "CADENT_TEST_TEXT",
    "CADENT_TEST_NO_INPUT",
    "CADENT_TEST_MIC_WILL_NOT_OPEN",
    "CADENT_LOG_TEXT",
    "CADENT_NO_TOASTS",
    "CADENT_UI_DO",
    "CADENT_UI_SNAPSHOT",
];

/// A Linux session whose directories were moved without its data directory
/// being named: a settings, cache or state directory of its own, or a
/// runtime directory outside `/run`, and no `XDG_DATA_HOME`. That is a run
/// put in scratch by half, and `~/.local/share` would be the real one.
fn moved_by_half(var: &dyn Fn(&str) -> Option<PathBuf>) -> bool {
    if var("XDG_DATA_HOME").is_some_and(|dir| dir.is_absolute()) {
        return false;
    }
    ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"]
        .iter()
        .any(|name| var(name).is_some())
        || var("XDG_RUNTIME_DIR").is_some_and(|dir| !dir.starts_with("/run"))
}

/// The folder the first start brings from, or none. A run that was given a
/// data folder of its own (`CADENT_DATA_DIR`, which `--data-dir` sets) is a
/// test or a second copy: it is never pointed at today's real folder, and
/// the variables that would locate that folder are not even read. Neither
/// is a run with a test variable set, nor a Linux session moved to scratch
/// by half. Only `CADENT_BRING_OVER_FROM` gives such a run something to
/// bring; `cadent-speech bring-over` is there for a person it leaves out.
pub fn first_start_source(system: System, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if let Some(named) = var(SOURCE_OVERRIDE) {
        return Some(named);
    }
    if var("CADENT_DATA_DIR").is_some() {
        return None;
    }
    if let Some(name) = TEST_VARIABLES.iter().find(|name| var(name).is_some()) {
        crate::info!("first start: {name} is set, so Cadent's folder is not looked for");
        return None;
    }
    if system == System::Linux && moved_by_half(var) {
        crate::info!(
            "first start: this session's directories were moved without XDG_DATA_HOME, so Cadent's folder is not looked for; `cadent-speech bring-over` brings it"
        );
        return None;
    }
    todays_folder(system, var)
}

/// What the first start brought, for the one notice that says so.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Arrival {
    /// What came across, a phrase each: "31 settings", "2 terms".
    pub brought: Vec<String>,
    /// What was changed on the way, or left, and why. A sentence each.
    pub changed: Vec<String>,
    /// Set when nothing was brought because this folder could not be
    /// written: everything was put back as it was.
    pub rolled_back: Option<String>,
}

impl Arrival {
    pub fn title(&self) -> &'static str {
        if self.rolled_back.is_some() {
            "Cadent — your settings could not be brought over"
        } else {
            "Cadent — your settings came with you"
        }
    }

    /// The notice, in one paragraph, kept short: Windows shows 255
    /// characters of one. The same words are in the log and in the marker.
    pub fn body(&self) -> String {
        if let Some(why) = &self.rolled_back {
            return format!(
                "Nothing was brought from Cadent and nothing here was changed ({why}). Cadent's own files are untouched. `cadent-speech bring-over` can try again."
            );
        }
        let mut words = format!("Brought from Cadent: {}.", self.brought.join(", "));
        for (said, change) in self.changed.iter().enumerate() {
            let left = self.changed.len() - said;
            let rest = format!(" And {left} more: see {MARKER}.");
            let room = if left > 1 { rest.chars().count() } else { 0 };
            if words.chars().count() + 1 + change.chars().count() + room > NOTICE_ROOM {
                words.push_str(&rest);
                break;
            }
            words.push(' ');
            words.push_str(change);
        }
        words
    }
}

/// A chord from today's Cadent as the keys that were pressed for it, when
/// that is not what it says. Today's Mac keycode table has 5 and 6 the wrong
/// way round, and its recorder writes a chord through the same table: a
/// person who pressed 5 has "6" in `config.json`, and today's app listens
/// for the 5 key. This app reads the keys as Carbon numbers them, so the two
/// change places on the way across. Nothing on Windows or Linux.
fn chord_as_pressed(chord: &str, system: System) -> Option<String> {
    if system != System::Mac {
        return None;
    }
    let parts: Vec<String> = chord
        .split('+')
        .map(|part| match part.trim() {
            "5" => "6".to_string(),
            "6" => "5".to_string(),
            _ => part.to_string(),
        })
        .collect();
    let pressed = parts.join("+");
    (pressed != chord).then_some(pressed)
}

/// Today's Cadent on a Mac names a microphone as PortAudio does, which is
/// Core Audio's name for it and the one this app lists. A chosen one that
/// is listed only under another spelling of that name is renamed. One that
/// is not listed is not connected: the choice is kept for when it is, the
/// default one records until then, and it is said.
#[cfg(target_os = "macos")]
fn microphone_as_named_here(
    mut raw: serde_json::Map<String, Value>,
    mut changed: Vec<String>,
) -> (serde_json::Map<String, Value>, Vec<String>) {
    use crate::platform::darwin::microphone::{todays_microphone_here, Microphone};
    let Some(name) = raw
        .get("input_device")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return (raw, changed);
    };
    match todays_microphone_here(&name, &crate::audio::input_devices()) {
        Microphone::Same => {}
        Microphone::Named(here) => {
            changed.push(format!("The microphone '{name}' is '{here}' here."));
            raw.insert("input_device".into(), Value::String(here));
        }
        Microphone::Away => changed.push(format!(
            "The microphone '{name}' isn't connected, so the default one is used until it is."
        )),
    }
    (raw, changed)
}

/// The settings as this app should start with them, and what was changed.
fn settings_for_a_first_start(
    mut raw: serde_json::Map<String, Value>,
    from: &Path,
    to: &Path,
) -> (serde_json::Map<String, Value>, Vec<String>) {
    let mut changed = Vec::new();
    // Start at login: today's Cadent still has its own entry, and this app
    // registering a second would start both. Left off, and said.
    if raw.remove("autostart") == Some(Value::Bool(true)) {
        changed.push("Start at login is off here while Cadent still starts at login.".to_string());
    }
    // Paused is where the old app happened to be left, not a choice to carry.
    raw.remove("paused");
    // setup_complete comes across as it is: somebody who finished setup is
    // not walked through it again. The speech model this engine needs is
    // fetched at start when it is missing, with its own notice.
    let text = |raw: &serde_json::Map<String, Value>, key: &str| {
        raw.get(key).and_then(Value::as_str).map(str::to_string)
    };
    if let Some(model) = text(&raw, "stt_model") {
        let nearest = if model.ends_with(".gguf") || model.contains("110m") {
            model.clone()
        } else if crate::models::is_multilingual(&model) {
            "parakeet-tdt-0.6b-v3".to_string()
        } else {
            "parakeet-tdt-0.6b-v2".to_string()
        };
        if nearest != model {
            changed.push(format!("Speech model '{model}' became Parakeet v2."));
            raw.insert("stt_model".into(), Value::String(nearest));
        }
    }
    if raw.contains_key("stt_engine") {
        raw.insert("stt_engine".into(), Value::String("parakeet".into()));
    }
    for (key, what) in [("stt_device", "speech"), ("llm_runtime", "cleanup")] {
        if let Some(runtime) = text(&raw, key).filter(|r| r != "auto" && r != "cpu") {
            changed.push(format!("The {what} runtime '{runtime}' became Automatic."));
            raw.insert(key.into(), Value::String("auto".into()));
        }
    }
    for key in ["hotkey", "cleanup_hotkey"] {
        if let Some(pressed) = text(&raw, key).and_then(|chord| chord_as_pressed(&chord, System::this())) {
            changed.push(
                "A hotkey's 5 and 6 changed places to match the keys: Cadent had them the wrong way round on a Mac."
                    .to_string(),
            );
            raw.insert(key.into(), Value::String(pressed));
        }
    }
    for (key, what) in [("hotkey", "dictation"), ("cleanup_hotkey", "cleanup")] {
        if let Some(chord) = text(&raw, key).filter(|chord| crate::keys::parse_combo(chord).is_err()) {
            changed.push(format!("The {what} hotkey '{chord}' became the usual one."));
            raw.remove(key);
        }
    }
    if let Some(model) = text(&raw, "llm_model_path") {
        if let Ok(inside) = Path::new(&model).strip_prefix(from) {
            raw.insert(
                "llm_model_path".into(),
                Value::String(to.join(inside).to_string_lossy().into_owned()),
            );
            if raw.get("cleanup_mode") == Some(&Value::Bool(true)) && !to.join(inside).is_file() {
                changed.push("The cleanup model downloads again.".to_string());
            }
        }
    }
    (raw, changed)
}

/// Today's Cadent on Linux names a microphone as PortAudio does
/// (`HDA Intel PCH: ALC898 Analog (hw:0,0)`, `pulse`) and this app as ALSA
/// describes it (`HDA Intel PCH, ALC898 Analog`, `PulseAudio Sound Server`).
/// The chosen one is renamed where it can be found here, and otherwise left
/// to the default, and either way it is said.
#[cfg(target_os = "linux")]
fn microphone_as_named_here(
    mut raw: serde_json::Map<String, Value>,
    mut changed: Vec<String>,
) -> (serde_json::Map<String, Value>, Vec<String>) {
    use crate::platform::linux::{todays_microphone_here, Microphone};
    let Some(name) = raw
        .get("input_device")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return (raw, changed);
    };
    match todays_microphone_here(&name, &crate::audio::input_devices()) {
        Microphone::Same => {}
        Microphone::Named(here) => {
            changed.push(format!("The microphone '{name}' is '{here}' here."));
            raw.insert("input_device".into(), Value::String(here));
        }
        Microphone::Away(here) => {
            changed.push(format!(
                "The microphone '{here}' isn't connected, so the default one is used until it is."
            ));
            raw.insert("input_device".into(), Value::String(here));
        }
        Microphone::Default(why) => {
            changed.push(format!(
                "The microphone '{name}' {why}, so the default one is used."
            ));
            raw.insert("input_device".into(), Value::Null);
        }
    }
    (raw, changed)
}

/// Today's Cadent on Windows stores whichever of a microphone's names was
/// picked from PortAudio's lists, and this app lists one of them
/// (`platform::win32::microphone`). The chosen one is renamed where it can
/// be found here, and otherwise left to the default, and either way it is
/// said.
#[cfg(windows)]
fn microphone_as_named_here(
    mut raw: serde_json::Map<String, Value>,
    mut changed: Vec<String>,
) -> (serde_json::Map<String, Value>, Vec<String>) {
    use crate::platform::win32::microphone::{known_microphones, todays_microphone_here, Microphone};
    let Some(name) = raw
        .get("input_device")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return (raw, changed);
    };
    match todays_microphone_here(&name, &crate::audio::input_devices(), &known_microphones()) {
        Microphone::Same => {}
        Microphone::Named(here) => {
            changed.push(format!("The microphone '{name}' is '{here}' here."));
            raw.insert("input_device".into(), Value::String(here));
        }
        Microphone::Away(kept) => {
            changed.push(format!(
                "The microphone '{kept}' isn't connected, so the default one is used until it is."
            ));
            raw.insert("input_device".into(), Value::String(kept));
        }
        Microphone::Default(why) => {
            changed.push(format!(
                "The microphone '{name}' {why}, so the default one is used."
            ));
            raw.insert("input_device".into(), Value::Null);
        }
    }
    (raw, changed)
}

/// Build everything in `staging`, then move it into `to`: the two word
/// files and the history first and `config.json` last, so that a start that
/// was cut short finds no settings and does it again from the beginning.
fn arrive(from: &Path, to: &Path, staging: &Path, stamp: &str) -> Result<Arrival, String> {
    let _ = std::fs::remove_dir_all(staging);
    std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    let mut arrival = Arrival::default();
    let mut ready: Vec<&str> = Vec::new();
    for found in survey(from) {
        let name = found.part.file();
        match found.part {
            Part::Models => {}
            Part::Vocabulary | Part::Snippets => match std::fs::read(from.join(name)) {
                Ok(bytes) => {
                    std::fs::write(staging.join(name), bytes).map_err(|e| e.to_string())?;
                    ready.push(name);
                    arrival.brought.push(found.what);
                }
                Err(e) => arrival.changed.push(format!(
                    "The {} could not be read and was left ({e}).",
                    found.part.name()
                )),
            },
            Part::History => {
                let snapshot = staging.join(name).to_string_lossy().into_owned();
                match read_only(&from.join(name)).and_then(|old| {
                    old.execute("VACUUM INTO ?1", [&snapshot])
                        .map_err(|e| e.to_string())
                }) {
                    Ok(_) => {
                        ready.push(name);
                        arrival.brought.push(found.what);
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(staging.join(name));
                        arrival
                            .changed
                            .push(format!("The history could not be read and was left ({e})."));
                    }
                }
            }
            Part::Settings => match object(&from.join(name)) {
                Some(raw) => {
                    let (settings, changed) = settings_for_a_first_start(raw, from, to);
                    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
                    let (settings, changed) = microphone_as_named_here(settings, changed);
                    arrival.brought.push(count(settings.len(), "setting", "settings"));
                    arrival.changed.extend(changed);
                    store::write_atomically(&staging.join(name), &store::to_text(&settings))
                        .map_err(|e| e.to_string())?;
                }
                None => arrival.changed.push(
                    "Cadent's config.json could not be read, so this app starts with its own settings."
                        .to_string(),
                ),
            },
        }
    }
    ready.extend(staging.join("config.json").is_file().then_some("config.json"));
    place(staging, to, &ready, stamp)?;
    let _ = std::fs::remove_dir_all(staging);
    Ok(arrival)
}

/// Move the staged files into place, all of them or none: when one cannot
/// be moved, the ones already moved are taken out again and whatever they
/// displaced is put back.
fn place(staging: &Path, to: &Path, names: &[&str], stamp: &str) -> Result<(), String> {
    let aside = |name: &str| to.join(format!("{name}.before-bring-over-{stamp}"));
    let mut placed: Vec<&str> = Vec::new();
    let moved = names.iter().try_for_each(|name| {
        let target = to.join(name);
        if target.exists() {
            std::fs::rename(&target, aside(name))?;
        }
        std::fs::rename(staging.join(name), &target)?;
        placed.push(name);
        Ok::<(), std::io::Error>(())
    });
    if let Err(e) = moved {
        for name in placed {
            let _ = std::fs::remove_file(to.join(name));
        }
        for name in names {
            if aside(name).exists() && !to.join(name).exists() {
                let _ = std::fs::rename(aside(name), to.join(name));
            }
        }
        return Err(e.to_string());
    }
    Ok(())
}

/// Bring a person's settings, words and history from today's Cadent, once,
/// at the first start of this app, without asking. Mike, 2027-01-01: "I
/// think we should migrate the existing settings every time without user
/// input"; read here as every user, with no prompt, once.
///
/// It runs only when this folder has no `config.json` and no marker, and
/// `from` holds something of Cadent's. `from` is only read. What it leaves
/// behind in `to` is either everything it brought and the marker, or, when
/// this folder could not be written, the marker alone. Returns what to tell
/// the person, or nothing when it did not run.
pub fn first_start(to: &Path, from: Option<&Path>, stamp: &str) -> Option<Arrival> {
    let from = from?;
    if to.join(MARKER).exists() || to.join("config.json").exists() || same_folder(from, to) {
        return None;
    }
    if !survey(from).iter().any(|found| found.part != Part::Models) {
        return None;
    }
    let staging = to.join(STAGING);
    let arrival = arrive(from, to, &staging, stamp).unwrap_or_else(|why| {
        let _ = std::fs::remove_dir_all(&staging);
        Arrival {
            rolled_back: Some(why),
            ..Arrival::default()
        }
    });
    let record = serde_json::json!({
        "_comment": "Written once, when this app first started and looked for settings from Cadent. While this file is here it never looks again.",
        "when": stamp,
        "from": from.to_string_lossy(),
        "brought": arrival.brought,
        "changed": arrival.changed,
        "rolled_back": arrival.rolled_back,
    });
    let _ = store::write_atomically(&to.join(MARKER), &store::to_text(record.as_object()?));
    Some(arrival)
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
    #[test]
    fn a_mac_chord_with_5_or_6_is_brought_as_the_key_that_was_pressed() {
        use super::{chord_as_pressed, System};
        assert_eq!(
            chord_as_pressed("<ctrl>+<alt>+6", System::Mac).as_deref(),
            Some("<ctrl>+<alt>+5")
        );
        assert_eq!(
            chord_as_pressed("<cmd>+5", System::Mac).as_deref(),
            Some("<cmd>+6")
        );
        assert_eq!(chord_as_pressed("<ctrl>+<cmd>", System::Mac), None);
        assert_eq!(chord_as_pressed("<ctrl>+f5", System::Mac), None);
        assert_eq!(chord_as_pressed("<ctrl>+<alt>+6", System::Windows), None);
        assert_eq!(chord_as_pressed("<ctrl>+<alt>+6", System::Linux), None);
    }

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

    type Asked = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

    fn looked_up(given: &[(&str, &str)]) -> (impl Fn(&str) -> Option<PathBuf>, Asked) {
        let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let given: Vec<(String, PathBuf)> = given
            .iter()
            .map(|(k, v)| (k.to_string(), PathBuf::from(v)))
            .collect();
        let seen = asked.clone();
        let var = move |name: &str| {
            seen.borrow_mut().push(name.to_string());
            given
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        (var, asked)
    }

    #[test]
    fn todays_folder_is_where_todays_app_keeps_it_on_each_system() {
        let (var, _) = looked_up(&[("LOCALAPPDATA", "C:/Users/a/AppData/Local"), ("HOME", "/home/a")]);
        assert_eq!(
            todays_folder(System::Windows, &var),
            Some(PathBuf::from("C:/Users/a/AppData/Local").join("Cadent"))
        );
        assert_eq!(
            todays_folder(System::Mac, &var),
            Some(PathBuf::from("/home/a/Library/Application Support/Cadent"))
        );
        assert_eq!(
            todays_folder(System::Linux, &var),
            Some(PathBuf::from("/home/a/.local/share/Cadent"))
        );
        let (var, _) = looked_up(&[("USERPROFILE", "C:/Users/a")]);
        assert_eq!(
            todays_folder(System::Windows, &var),
            Some(
                PathBuf::from("C:/Users/a")
                    .join("AppData")
                    .join("Local")
                    .join("Cadent")
            )
        );
        assert_eq!(todays_folder(System::Mac, &var), None);
        let xdg = if cfg!(windows) { "C:/data" } else { "/data" };
        let (var, _) = looked_up(&[("XDG_DATA_HOME", xdg), ("HOME", "/home/a")]);
        assert_eq!(
            todays_folder(System::Linux, &var),
            Some(PathBuf::from(xdg).join("Cadent"))
        );
        let (var, _) = looked_up(&[("XDG_DATA_HOME", "relative/data"), ("HOME", "/home/a")]);
        assert_eq!(
            todays_folder(System::Linux, &var),
            Some(PathBuf::from("/home/a/.local/share/Cadent"))
        );
    }

    #[test]
    fn a_run_on_a_data_folder_of_its_own_never_looks_for_todays_real_folder() {
        for system in [System::Windows, System::Mac, System::Linux] {
            let (var, asked) = looked_up(&[
                ("CADENT_DATA_DIR", "/scratch/data"),
                ("LOCALAPPDATA", "C:/Users/a/AppData/Local"),
                ("USERPROFILE", "C:/Users/a"),
                ("HOME", "/home/a"),
                ("XDG_DATA_HOME", "/home/a/.local/share"),
            ]);
            assert_eq!(first_start_source(system, &var), None);
            assert_eq!(
                *asked.borrow(),
                [SOURCE_OVERRIDE, "CADENT_DATA_DIR"],
                "{system:?}"
            );
        }
        let f = folders("own-folder");
        an_old_folder(&f);
        assert_eq!(first_start(&f.to, None, "T"), None);
        assert!(everything_in(&f.to).is_empty());
    }

    /// A run that moved only its settings, cache, state or runtime directory
    /// to scratch, or that carries a test variable, would otherwise find the
    /// real folder under `HOME`.
    #[test]
    fn a_run_moved_to_scratch_by_half_or_carrying_a_test_variable_never_finds_the_real_folder() {
        let real = Some(PathBuf::from("/home/a/.local/share/Cadent"));
        let (var, _) = looked_up(&[("HOME", "/home/a"), ("XDG_RUNTIME_DIR", "/run/user/1000")]);
        assert_eq!(first_start_source(System::Linux, &var), real);
        for (name, scratch) in [
            ("XDG_CONFIG_HOME", "/home/a/scratch/config"),
            ("XDG_CACHE_HOME", "/home/a/scratch/cache"),
            ("XDG_STATE_HOME", "/home/a/scratch/state"),
            ("XDG_RUNTIME_DIR", "/home/a/scratch/run"),
        ] {
            let (var, _) = looked_up(&[("HOME", "/home/a"), (name, scratch)]);
            assert_eq!(first_start_source(System::Linux, &var), None, "{name}");
            let data = if cfg!(windows) {
                "C:/scratch/data"
            } else {
                "/home/a/scratch/data"
            };
            let (var, _) = looked_up(&[("HOME", "/home/a"), (name, scratch), ("XDG_DATA_HOME", data)]);
            assert_eq!(
                first_start_source(System::Linux, &var),
                Some(PathBuf::from(data).join("Cadent")),
                "{name}"
            );
        }
        for name in TEST_VARIABLES {
            for system in [System::Windows, System::Mac, System::Linux] {
                let (var, _) = looked_up(&[
                    ("HOME", "/home/a"),
                    ("LOCALAPPDATA", "C:/Users/a/AppData/Local"),
                    (name, "1"),
                ]);
                assert_eq!(first_start_source(system, &var), None, "{name} {system:?}");
            }
        }
    }

    #[test]
    fn only_the_override_gives_such_a_run_something_to_bring_and_a_plain_run_gets_todays() {
        let (var, _) = looked_up(&[
            (SOURCE_OVERRIDE, "/scratch/old"),
            ("CADENT_DATA_DIR", "/scratch/data"),
        ]);
        assert_eq!(
            first_start_source(System::Linux, &var),
            Some(PathBuf::from("/scratch/old"))
        );
        let (var, _) = looked_up(&[("HOME", "/home/a")]);
        assert_eq!(
            first_start_source(System::Mac, &var),
            Some(PathBuf::from("/home/a/Library/Application Support/Cadent"))
        );
    }

    fn a_set_up_cadent(f: &Folders) {
        an_old_folder(f);
        write(
            &f.from.join("config.json"),
            json!({
                "_comment": "kept",
                "hotkey": "<ctrl>+<alt>+d",
                "cleanup_hotkey": "<ctrl>+<nonsense>",
                "autostart": true,
                "paused": true,
                "setup_complete": true,
                "stt_engine": "faster-whisper",
                "stt_model": "distil-small.en",
                "stt_device": "cuda",
                "llm_runtime": "cpu",
                "cleanup_mode": true,
                "llm_model_path": f.from.join("models/llm/small.gguf").to_string_lossy(),
                "app_overrides": [{"process": "code.exe", "strategy": "clipboard", "learned": true}],
                "a_key_this_app_does_not_know": 7,
            }),
        );
    }

    #[test]
    fn the_first_start_brings_settings_words_and_history_and_leaves_cadents_folder_as_it_was() {
        let f = folders("first-start");
        a_set_up_cadent(&f);
        let before = everything_in(&f.from);
        let arrival = first_start(&f.to, Some(&f.from), "T").unwrap();
        assert_eq!(everything_in(&f.from), before);
        assert_eq!(arrival.rolled_back, None);
        assert_eq!(
            arrival.brought,
            ["11 settings", "2 terms", "1 snippet", "2 dictations"]
        );

        let config = store::read_raw(&f.to.join("config.json")).unwrap();
        assert_eq!(config["hotkey"], "<ctrl>+<alt>+d");
        assert_eq!(config["setup_complete"], true);
        assert_eq!(config["app_overrides"][0]["process"], "code.exe");
        assert_eq!(config["a_key_this_app_does_not_know"], 7);
        assert_eq!(config["_comment"], "kept");
        assert_eq!(config["llm_runtime"], "cpu");
        for left in ["autostart", "paused", "cleanup_hotkey"] {
            assert!(!config.contains_key(left), "{left}");
        }
        assert_eq!(config["stt_model"], "parakeet-tdt-0.6b-v2");
        assert_eq!(config["stt_engine"], "parakeet");
        assert_eq!(config["stt_device"], "auto");
        assert_eq!(
            Path::new(config["llm_model_path"].as_str().unwrap()),
            f.to.join("models/llm/small.gguf")
        );
        assert!(
            !f.to.join("models").exists(),
            "no model is copied at a first start"
        );
        let parsed = crate::config::parse(&Value::Object(config));
        assert!(!parsed.autostart && !parsed.paused && parsed.setup_complete);
        assert_eq!(
            parsed.cleanup_hotkey,
            crate::config::Config::default().cleanup_hotkey
        );

        let said = arrival.changed.join("\n");
        for part in [
            "Start at login is off here",
            "'distil-small.en' became Parakeet v2",
            "speech runtime 'cuda' became Automatic",
            "cleanup hotkey '<ctrl>+<nonsense>' became the usual one",
            "cleanup model downloads again",
        ] {
            assert!(said.contains(part), "{part}\n{said}");
        }
        assert_eq!(arrival.changed.len(), 5);
        assert!(arrival
            .body()
            .starts_with("Brought from Cadent: 11 settings, 2 terms, 1 snippet, 2 dictations."));
        assert!(arrival.body().chars().count() <= 250, "{}", arrival.body());
        assert!(
            arrival.body().ends_with(" more: see brought-over.json."),
            "{}",
            arrival.body()
        );
        let few = Arrival {
            brought: vec!["29 settings".into()],
            changed: vec!["Speech model 'distil-small.en' became Parakeet v2.".into()],
            rolled_back: None,
        };
        assert_eq!(
            few.body(),
            "Brought from Cadent: 29 settings. Speech model 'distil-small.en' became Parakeet v2."
        );

        assert!(std::fs::read_to_string(f.to.join("vocabulary.json"))
            .unwrap()
            .contains("Kubernetes"));
        assert!(f.to.join("snippets.json").exists());
        drop(History::open(&f.to.join("history.db")).unwrap());
        assert_eq!(rows(&f.to.join("history.db")).len(), 2);
        assert!(!f.to.join(STAGING).exists());
        let marker = store::read_raw(&f.to.join(MARKER)).unwrap();
        assert_eq!(marker["when"], "T");
        assert_eq!(marker["brought"].as_array().unwrap().len(), 4);
        assert_eq!(marker["rolled_back"], Value::Null);
    }

    #[test]
    fn it_happens_once_and_a_later_start_or_a_reset_setting_is_never_written_over() {
        let f = folders("once");
        a_set_up_cadent(&f);
        assert!(first_start(&f.to, Some(&f.from), "1").is_some());
        write(&f.to.join("config.json"), json!({"hotkey": "<ctrl>+<alt>+r"}));
        let after = everything_in(&f.to);
        assert_eq!(first_start(&f.to, Some(&f.from), "2"), None);
        assert_eq!(everything_in(&f.to), after);
        std::fs::remove_file(f.to.join("config.json")).unwrap();
        assert_eq!(first_start(&f.to, Some(&f.from), "3"), None);
        assert!(!f.to.join("config.json").exists());
    }

    #[test]
    fn a_folder_that_has_settings_already_or_a_source_with_nothing_of_cadents_is_left_alone() {
        let f = folders("already");
        a_set_up_cadent(&f);
        write(&f.to.join("config.json"), json!({"hotkey": "<ctrl>+<alt>+r"}));
        let before = everything_in(&f.to);
        assert_eq!(first_start(&f.to, Some(&f.from), "T"), None);
        assert_eq!(everything_in(&f.to), before);

        let g = folders("nothing-there");
        assert_eq!(first_start(&g.to, Some(&g.from), "T"), None);
        assert_eq!(
            first_start(&g.to, Some(&g.root.join("no-such-folder")), "T"),
            None
        );
        std::fs::write(g.from.join("models/llm/only.gguf"), b"GGUF").unwrap();
        assert_eq!(first_start(&g.to, Some(&g.from), "T"), None);
        assert!(everything_in(&g.to).is_empty());
        assert_eq!(first_start(&g.from, Some(&g.from), "T"), None);
    }

    #[test]
    fn what_cannot_be_read_is_left_and_said_and_the_rest_still_comes() {
        let f = folders("unreadable");
        a_set_up_cadent(&f);
        std::fs::write(f.from.join("config.json"), "{not json").unwrap();
        std::fs::write(f.from.join("history.db"), "not a database").unwrap();
        let arrival = first_start(&f.to, Some(&f.from), "T").unwrap();
        assert_eq!(arrival.rolled_back, None);
        assert_eq!(arrival.brought, ["2 terms", "1 snippet"]);
        assert_eq!(arrival.changed.len(), 2);
        assert!(!f.to.join("config.json").exists() && !f.to.join("history.db").exists());
        assert!(f.to.join("vocabulary.json").exists() && f.to.join(MARKER).exists());
    }

    /// Every value today's Linux build can have written (`cadent/config.py`,
    /// `cadent/platform/keycodes.py` and `cadent/platform/linux/__init__.py`)
    /// arrives as something this app runs with.
    #[test]
    fn what_todays_linux_build_writes_arrives_as_something_that_works() {
        let (from, to) = (Path::new("/old"), Path::new("/new"));
        let arrives = |key: &str, value: Value| {
            let mut raw = serde_json::Map::new();
            raw.insert(key.to_string(), value);
            settings_for_a_first_start(raw, from, to)
        };
        for chord in [
            "<ctrl>+<cmd>",
            "<ctrl>+<shift>+<alt>",
            "<ctrl>+<cmd>+space",
            "<ctrl>+<cmd>+c",
            "<lctrl>+<rshift>+a",
            "<ctrl_l>+<alt_r>+f9",
            "<shift_r>+<cmd_l>+7",
            "<rcmd>+f24",
            "f13",
        ] {
            let (kept, changed) = arrives("hotkey", json!(chord));
            assert_eq!(kept.get("hotkey"), Some(&json!(chord)), "{chord}");
            assert!(changed.is_empty(), "{chord}: {changed:?}");
        }
        for (device, expected) in [("auto", "auto"), ("cpu", "cpu"), ("cuda", "auto")] {
            assert_eq!(
                arrives("stt_device", json!(device)).0.get("stt_device"),
                Some(&json!(expected))
            );
        }
        for runtime in ["auto", "cpu"] {
            assert!(arrives("llm_runtime", json!(runtime)).1.is_empty());
        }
        for method in [
            "type",
            "clipboard",
            "clipboard-no-restore",
            "notify-only",
            "sendinput",
        ] {
            let (kept, changed) = arrives("injection_method", json!(method));
            assert!(changed.is_empty());
            let cfg = crate::config::parse(&Value::Object(kept));
            assert!(
                crate::config::INJECTION_STRATEGIES.contains(&cfg.injection_method.as_deref().unwrap_or("")),
                "{method}"
            );
        }
        for (engine, model, expected) in [
            ("faster-whisper", "tiny.en", "parakeet-tdt-0.6b-v2"),
            ("faster-whisper", "distil-small.en", "parakeet-tdt-0.6b-v2"),
            ("parakeet", "parakeet-tdt-0.6b-v2", "parakeet-tdt-0.6b-v2"),
        ] {
            let mut raw = serde_json::Map::new();
            raw.insert("stt_engine".into(), json!(engine));
            raw.insert("stt_model".into(), json!(model));
            let (kept, _) = settings_for_a_first_start(raw, from, to);
            assert_eq!(kept.get("stt_model"), Some(&json!(expected)), "{model}");
            assert_eq!(kept.get("stt_engine"), Some(&json!("parakeet")));
        }
        let rule = json!([{"process": "org.kde.konsole", "strategy": "clipboard", "paste_chord": "ctrl+shift+v", "learned": true}]);
        let (kept, _) = arrives("app_overrides", rule.clone());
        let cfg = crate::config::parse(&Value::Object(kept));
        assert_eq!(cfg.app_overrides[0].process, "org.kde.konsole");
        assert_eq!(cfg.app_overrides[0].paste_chord, "ctrl+shift+v");
    }

    /// Scratch XDG folders alone keep a run away from the real home: with an
    /// absolute `XDG_DATA_HOME`, today's folder is looked for under it and
    /// `HOME` is not even asked for.
    #[test]
    fn an_absolute_xdg_data_home_is_where_linux_looks_and_home_is_never_read() {
        let scratch = if cfg!(windows) {
            "C:/scratch/data"
        } else {
            "/scratch/data"
        };
        let (var, asked) = looked_up(&[("XDG_DATA_HOME", scratch), ("HOME", "/home/a")]);
        assert_eq!(
            first_start_source(System::Linux, &var),
            Some(PathBuf::from(scratch).join("Cadent"))
        );
        assert!(
            !asked.borrow().iter().any(|name| name == "HOME"),
            "{:?}",
            asked.borrow()
        );
    }

    #[test]
    fn a_first_start_that_cannot_finish_puts_everything_back_and_says_so_once() {
        let f = folders("rolled-back");
        a_set_up_cadent(&f);
        std::fs::write(f.to.join("history.db"), "what was here").unwrap();
        let in_the_way = f.to.join("history.db.before-bring-over-T");
        std::fs::create_dir_all(in_the_way.join("kept")).unwrap();
        let old = everything_in(&f.from);
        let arrival = first_start(&f.to, Some(&f.from), "T").unwrap();
        assert!(arrival.rolled_back.is_some());
        assert!(arrival.brought.is_empty());
        assert!(arrival
            .body()
            .starts_with("Nothing was brought from Cadent and nothing here was changed"));
        assert_eq!(
            arrival.title(),
            "Cadent — your settings could not be brought over"
        );
        assert_eq!(
            std::fs::read_to_string(f.to.join("history.db")).unwrap(),
            "what was here"
        );
        for name in ["config.json", "vocabulary.json", "snippets.json", STAGING] {
            assert!(!f.to.join(name).exists(), "{name}");
        }
        assert_eq!(everything_in(&f.from), old);
        assert_eq!(
            store::read_raw(&f.to.join(MARKER)).unwrap()["rolled_back"]
                .as_str()
                .map(str::is_empty),
            Some(false)
        );
        assert_eq!(first_start(&f.to, Some(&f.from), "U"), None);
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
