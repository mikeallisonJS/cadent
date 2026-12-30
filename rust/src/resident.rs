//! The resident process: tray, hotkey, microphone, speech and injection, in
//! one loop. `cadent/app.py` without its windows.
//!
//! The loop owns every decision and does none of the slow work. A dictation
//! is transcribed, corrected, cleaned and inserted on a thread of its own and
//! comes back as a report; a model download and a model load do the same.

use crate::audio::{Level, Recorder};
use crate::chord::{Action, ChordStateMachine, Mode, TapChord};
use crate::cleanup_server::{CleanupSession, Landing, Listener, LoadRequest};
use crate::config::{self, Config};
use crate::fetch::{Canceller, Download, Failure, Progress};
use crate::history::History;
use crate::inject::{learn_override, InjectionResult, Injector, Outcome as Inserted};
use crate::ledger::{Fault, Ledger};
use crate::pill::{self, Policy, State};
use crate::pipeline::{Inserter, Outcome, Pipeline, Report};
use crate::platform::{self, Autostart, Capabilities, Clipboard, FocusedApp, Keyboard, Pill, Tier};
use crate::speech::session::{WorkerEngine, IDLE};
use crate::speech::{self, Landed, SpeechEngine, SAMPLE_RATE};
use crate::store::ConfigStore;
use crate::tray::{Command, Tone, Tray};
use crate::{models, snippets, vocabulary};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SPEECH_MODEL: &str = "speech model";
const CLEANUP_MODEL: &str = "cleanup model";

enum Event {
    Chord(Action, Instant),
    Tray(Command),
    Speech(Result<(), String>),
    CleanupTap,
    Cleanup(Result<(Landing, Duration), String>),
    Cleaning,
    Report(Box<Report>, Instant),
    Download(&'static str, Progress),
    Downloaded(&'static str, Result<(), Failure>),
    Quit,
}

#[cfg(unix)]
fn block_signals(signals: &[libc::c_int]) -> libc::sigset_t {
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in signals {
            libc::sigaddset(&mut set, *signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    }
}

/// SIGTERM and SIGINT end the loop cleanly, so the worker closes its model.
/// With `CADENT_TEST_SIGNALS` set, SIGUSR1 and SIGUSR2 stand in for the
/// hotkey going down and up, which is how the bench drives a dictation.
#[cfg(unix)]
fn watch_signals(events: Sender<Event>) {
    let test_signals = std::env::var_os("CADENT_TEST_SIGNALS").is_some();
    let mut wanted = vec![libc::SIGTERM, libc::SIGINT];
    if test_signals {
        wanted.extend([libc::SIGUSR1, libc::SIGUSR2]);
    }
    let set = block_signals(&wanted);
    let _ = std::thread::Builder::new()
        .name("cadent-signals".into())
        .spawn(move || loop {
            let mut signal: libc::c_int = 0;
            if unsafe { libc::sigwait(&set, &mut signal) } != 0 {
                return;
            }
            let event = match signal {
                libc::SIGUSR1 => Event::Chord(Action::Start, Instant::now()),
                libc::SIGUSR2 => Event::Chord(Action::Stop, Instant::now()),
                _ => Event::Quit,
            };
            if events.send(event).is_err() {
                return;
            }
        });
}

/// Windows has no signals to send a process without a console. A named event
/// ends the loop cleanly instead, and with `CADENT_TEST_SIGNALS` set others
/// stand in for the hotkey and for the tray's menu; `cadent signal <pid>
/// <name>` raises them.
#[cfg(windows)]
fn watch_signals(events: Sender<Event>) {
    use platform::win32::testing::{Signal, Signals};
    let signals = Signals::create(std::env::var_os("CADENT_TEST_SIGNALS").is_some());
    let _ = std::thread::Builder::new()
        .name("cadent-signals".into())
        .spawn(move || {
            while let Some(signal) = signals.wait() {
                let event = match signal {
                    Signal::Down => Event::Chord(Action::Start, Instant::now()),
                    Signal::Up => Event::Chord(Action::Stop, Instant::now()),
                    Signal::Quit => Event::Quit,
                    Signal::Pause => Event::Tray(Command::TogglePause),
                    Signal::Cleanup => Event::Tray(Command::ToggleCleanup),
                    Signal::Autostart => Event::Tray(Command::ToggleAutostart),
                    Signal::CancelDownload => Event::Tray(Command::CancelDownload),
                };
                if events.send(event).is_err() {
                    return;
                }
            }
        });
}

struct Microphone {
    recorder: Recorder,
    fake: Option<Vec<f32>>,
}

impl Microphone {
    fn new(cfg: &Config) -> Microphone {
        let fake =
            std::env::var_os("CADENT_FAKE_MIC").and_then(|path| match crate::wav::read(Path::new(&path)) {
                Ok(clip) => Some(crate::audio::resample(
                    &clip.samples,
                    clip.sample_rate,
                    SAMPLE_RATE,
                )),
                Err(e) => {
                    crate::warn!("CADENT_FAKE_MIC: {e}");
                    None
                }
            });
        Microphone {
            recorder: Recorder::new(cfg.input_device.clone(), cfg.max_utterance_seconds),
            fake,
        }
    }

    /// A clip standing in for the microphone gives the meter the clip's own
    /// loudness to show.
    fn start(&self) {
        match &self.fake {
            Some(samples) => self.recorder.level().set(crate::audio::rms(samples)),
            None => self.recorder.start(),
        }
    }

    fn stop(&self) -> Vec<f32> {
        match &self.fake {
            Some(samples) => {
                self.recorder.level().set(0.0);
                samples.clone()
            }
            None => self.recorder.stop(),
        }
    }

    fn level(&self) -> Level {
        self.recorder.level()
    }
}

/// `CADENT_ONLY_APP`: insert into this app and leave every other one alone.
struct OnlyInto {
    app: String,
    inner: Arc<dyn Inserter>,
}

impl Inserter for OnlyInto {
    fn focused_app_name(&self) -> String {
        self.inner.focused_app_name()
    }

    fn insert(&self, text: &str, app_name: &str) -> InjectionResult {
        if self.app.eq_ignore_ascii_case(app_name) {
            return self.inner.insert(text, app_name);
        }
        InjectionResult {
            outcome: Inserted::NotifyOnly,
            on_clipboard: false,
            detail: format!("CADENT_ONLY_APP is {}", self.app),
            typing_failed: false,
        }
    }
}

/// `CADENT_TEST_TEXT`: whatever was said, this is the transcript. Several
/// texts separated by `|` are given in turn, one for each dictation.
struct Says {
    texts: Vec<String>,
    next: std::sync::atomic::AtomicUsize,
    inner: Arc<dyn SpeechEngine>,
}

impl SpeechEngine for Says {
    fn prepare(&self) {
        self.inner.prepare();
    }

    fn transcribe(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        let heard = self.inner.transcribe(pcm, vocabulary)?;
        if pcm.iter().all(|sample| *sample == 0.0) {
            return Ok(heard);
        }
        let turn = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(self.texts[turn % self.texts.len()].clone())
    }

    fn landed(&self) -> Option<Landed> {
        self.inner.landed()
    }

    fn release(&self) {
        self.inner.release();
    }
}

/// The injector, with the rules learned since start laid over the rules it
/// began with. The list is shared with the loop, which is what adds to it.
struct Learning {
    rules: Arc<Mutex<Vec<config::AppOverride>>>,
    default_strategy: String,
    capabilities: Capabilities,
    keyboard: Arc<dyn Keyboard>,
    clipboard: Arc<dyn Clipboard>,
    focused_app: Arc<dyn FocusedApp>,
}

impl Learning {
    fn injector(&self) -> Injector {
        Injector {
            overrides: self.rules.lock().unwrap().clone(),
            default_strategy: self.default_strategy.clone(),
            capabilities: self.capabilities.clone(),
            keyboard: self.keyboard.clone(),
            clipboard: self.clipboard.clone(),
            focused_app: self.focused_app.clone(),
            modifier_timeout: Duration::from_secs(2),
        }
    }
}

impl Inserter for Learning {
    fn focused_app_name(&self) -> String {
        self.focused_app.name()
    }

    fn insert(&self, text: &str, app_name: &str) -> InjectionResult {
        self.injector().insert(text, app_name)
    }
}

/// `CADENT_TEST_NO_INPUT`: send nothing anywhere, and answer as the injector
/// would if typing failed and pasting worked. An app with no rule yet gets a
/// fallback, and one whose rule says paste gets an insertion, so the learning
/// of a rule can be followed from one dictation to the next with no window
/// to type into.
struct Pretends {
    overrides: Arc<Mutex<Vec<config::AppOverride>>>,
    app: String,
}

impl Inserter for Pretends {
    fn focused_app_name(&self) -> String {
        self.app.clone()
    }

    fn insert(&self, _text: &str, app_name: &str) -> InjectionResult {
        let rule = crate::inject::resolve_override(app_name, &self.overrides.lock().unwrap(), "type");
        let typed = rule.strategy == "type";
        InjectionResult {
            outcome: if typed {
                Inserted::Fallback
            } else {
                Inserted::Inserted
            },
            on_clipboard: false,
            detail: format!("pretended; the rule for this app is {}", rule.strategy),
            typing_failed: typed,
        }
    }
}

/// `CADENT_TEST_TYPING_FAILS`: typing reports a short send, as an app that
/// swallows synthetic keys makes it do, so the paste rung and the rule that
/// is learned from it can be exercised.
struct TypingFails(Arc<dyn Keyboard>);

impl Keyboard for TypingFails {
    fn send_text(&self, _text: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        self.0.send_chord(keys)
    }

    fn modifiers_down(&self) -> bool {
        self.0.modifiers_down()
    }

    fn send_mask_key(&self) {
        self.0.send_mask_key();
    }
}

/// The cleanup session's news, carried to the loop.
struct Tells(Sender<Event>);

impl Listener for Tells {
    fn ready(&self, landing: Landing, load: Duration) {
        let _ = self.0.send(Event::Cleanup(Ok((landing, load))));
    }

    fn failed(&self, detail: &str) {
        let _ = self.0.send(Event::Cleanup(Err(detail.to_string())));
    }
}

/// A download under way: which file, and how to stop it.
struct Fetching {
    what: &'static str,
    file: PathBuf,
    canceller: Canceller,
    reported: bool,
}

struct App {
    data_dir: PathBuf,
    cfg: Config,
    store: ConfigStore,
    events: Sender<Event>,
    tray: Tray,
    ledger: Ledger,
    pill: Option<Arc<dyn Pill>>,
    policy: Policy,
    /// A pill change that has to wait: the floor before a hide, or the end
    /// of a state that leaves by itself.
    pill_due: Option<Instant>,
    microphone: Microphone,
    engine: Arc<dyn SpeechEngine>,
    pipeline: Arc<Pipeline>,
    overrides: Arc<Mutex<Vec<config::AppOverride>>>,
    cleanup: Arc<CleanupSession>,
    /// Cleanup is wanted and its model has to wait for another download.
    cleanup_waits: bool,
    autostart: Option<Box<dyn Autostart>>,
    recording_until: Option<Instant>,
    speech_ready: bool,
    speech_files: Vec<PathBuf>,
    fetching: Option<Fetching>,
    landed: Option<Landed>,
    hotkey_ok: bool,
    permission_poll: bool,
    focused_app: Arc<dyn FocusedApp>,
}

fn megabytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{} MB", (bytes as f64 / 1e6).round())
    }
}

impl App {
    fn toast(&self, title: &str, body: &str, tone: Tone) {
        self.tray.notify(title, body, tone);
    }

    fn refresh(&mut self) {
        if self.permission_poll {
            let granted = self.focused_app.permission_granted();
            self.ledger.set_fault(Fault::PermissionNeeded, !granted);
        }
        let (paused, cleanup) = (self.cfg.paused, self.cfg.cleanup_mode);
        let mark = self.ledger.mark(paused);
        let status = self.ledger.status_line(paused, cleanup);
        let tooltip = self.ledger.tooltip(paused, cleanup);
        let autostart = self.autostart.as_ref().map(|a| (a.label(), a.is_enabled()));
        let downloading = self.fetching.is_some();
        let permission_owed = self.permission_poll && !self.focused_app.permission_granted();
        self.tray.update(move |view| {
            view.mark = mark;
            view.status = status;
            view.tooltip = tooltip;
            view.paused = paused;
            view.cleanup = cleanup;
            view.autostart = autostart;
            view.downloading = downloading;
            view.permission_owed = permission_owed;
        });
    }

    /// Ask the policy for a pill state and draw what it allows, now or once
    /// the pill has been up long enough to read.
    fn show_pill(&mut self, state: State, detail: &str) {
        let Some(pill) = self.pill.clone() else {
            return;
        };
        let now = Instant::now();
        let (frame, wait) = self.policy.request(state, self.cfg.cleanup_mode, detail, now);
        if frame.visible() {
            self.pill_due = frame.timeout.map(|after| now + after);
            pill.show_frame(&frame);
        } else if wait.is_zero() {
            self.pill_due = None;
            pill.show_frame(&frame);
        } else {
            self.pill_due = Some(now + wait);
        }
    }

    fn pill_timer(&mut self) {
        if self.pill_due.is_some_and(|due| Instant::now() >= due) {
            self.pill_due = None;
            self.policy
                .request(State::Hidden, false, "", Instant::now() + pill::MIN_VISIBLE);
            if let Some(pill) = &self.pill {
                pill.show_frame(&pill::Frame::hidden());
            }
        }
    }

    fn failure(&mut self, label: &str) {
        if self.pill.is_some() {
            self.show_pill(State::Failure, label);
        } else {
            self.toast("Cadent", label, Tone::Warning);
        }
    }

    /// Make sure every file the speech plan may load is on disk, one
    /// download at a time, then bring the model up.
    fn ensure_speech(&mut self) {
        let missing = self.speech_files.iter().find(|file| !file.is_file()).cloned();
        let Some(file) = missing else {
            self.start_speech();
            return;
        };
        let Some(model) = models::known(&file) else {
            let detail = format!(
                "'{}' isn't a model Cadent can download, and there's no file at {}.",
                file.file_name().unwrap_or_default().to_string_lossy(),
                file.display()
            );
            self.ledger.set_fault(Fault::ModelFailed, true);
            self.toast("Cadent — speech model failed to load", &detail, Tone::Warning);
            return;
        };
        self.toast(
            "Cadent — one-time model download",
            &format!(
                "Downloading speech model '{}' ({}) from Hugging Face. This is the only network activity Cadent performs. Dictation is disabled until it finishes.",
                model.file,
                megabytes(model.size)
            ),
            Tone::Information,
        );
        self.fetch(SPEECH_MODEL, model, file);
    }

    fn fetch(&mut self, what: &'static str, model: &'static models::ModelFile, file: PathBuf) {
        let download = match Download::start(model, &file) {
            Ok(download) => download,
            Err(e) => {
                let _ = self.events.send(Event::Downloaded(what, Err(Failure::Other(e))));
                return;
            }
        };
        self.fetching = Some(Fetching {
            what,
            file,
            canceller: download.canceller(),
            reported: false,
        });
        self.ledger.set_activity(Some(Ledger::download(what, 0)));
        let events = self.events.clone();
        let _ = std::thread::Builder::new()
            .name("cadent-download".into())
            .spawn(move || {
                let mut last = u64::MAX;
                let outcome = download.wait(&mut |reading| {
                    if reading.percent() != last {
                        last = reading.percent();
                        let _ = events.send(Event::Download(what, reading));
                    }
                });
                let _ = events.send(Event::Downloaded(what, outcome));
            });
    }

    fn downloaded(&mut self, what: &'static str, outcome: Result<(), Failure>) {
        let file = self.fetching.take().map(|f| f.file);
        self.ledger.set_activity(None);
        match outcome {
            Ok(()) => {
                crate::info!(
                    "download: {what} is on disk at {}",
                    file.as_deref().unwrap_or(Path::new("?")).display()
                );
                if what == SPEECH_MODEL {
                    self.ensure_speech();
                }
                if what == CLEANUP_MODEL || std::mem::take(&mut self.cleanup_waits) {
                    self.reconcile_cleanup();
                }
            }
            Err(Failure::Cancelled) => crate::info!("download: {what} stopped; what arrived is kept"),
            Err(failure) => {
                crate::warn!("download: {what}: {failure}");
                let fault = if what == SPEECH_MODEL {
                    Fault::ModelFailed
                } else {
                    Fault::CleanupFailed
                };
                self.ledger.set_fault(fault, true);
                self.toast(
                    &format!("Cadent — {what} download failed"),
                    &format!(
                        "{failure}. It will carry on from where it stopped the next time Cadent starts."
                    ),
                    Tone::Warning,
                );
            }
        }
    }

    /// Load the model in the background and warm it up, so that none of it is
    /// on the path of a key press.
    fn start_speech(&mut self) {
        let (engine, events) = (self.engine.clone(), self.events.clone());
        let _ = std::thread::Builder::new()
            .name("cadent-speech-start".into())
            .spawn(move || {
                let outcome = engine.transcribe(&[0.0; SAMPLE_RATE as usize], &[]).map(drop);
                let _ = events.send(Event::Speech(outcome));
            });
    }

    fn start(&mut self) {
        if self.cfg.paused {
            self.show_pill(State::Paused, "");
            return;
        }
        if self.recording_until.is_some() {
            return;
        }
        self.microphone.start();
        self.engine.prepare();
        self.recording_until =
            Some(Instant::now() + Duration::from_secs(self.cfg.max_utterance_seconds as u64));
        self.show_pill(State::Recording, "");
    }

    fn discard(&mut self) {
        if self.recording_until.take().is_some() {
            let _ = self.microphone.stop();
            self.show_pill(State::Cancelled, "");
        }
    }

    fn stop(&mut self, released: Instant) {
        if self.recording_until.take().is_none() {
            return;
        }
        let audio = self.microphone.stop();
        self.show_pill(State::Transcribing, "");
        if !self.speech_ready {
            let report = Report {
                outcome: Outcome::NotReady,
                detail: "speech model is still loading".into(),
                ..empty_report()
            };
            let _ = self.events.send(Event::Report(Box::new(report), released));
            return;
        }
        let (pipeline, events, cleanup) = (self.pipeline.clone(), self.events.clone(), self.cfg.cleanup_mode);
        let _ = std::thread::Builder::new()
            .name("cadent-dictation".into())
            .spawn(move || {
                let signal = events.clone();
                let report = pipeline.process(&audio, cleanup, &|| {
                    let _ = signal.send(Event::Cleaning);
                });
                let _ = events.send(Event::Report(Box::new(report), released));
            });
    }

    fn max_utterance(&mut self) {
        if self.recording_until.is_some_and(|until| Instant::now() >= until) {
            self.toast(
                "Cadent",
                &format!(
                    "Stopped at {} s — transcribing what was captured.",
                    self.cfg.max_utterance_seconds
                ),
                Tone::Information,
            );
            self.stop(Instant::now());
        }
    }

    fn report(&mut self, report: Report, released: Instant) {
        let release_to_text = report
            .text_ready
            .map(|at| at.saturating_duration_since(released).as_millis());
        crate::info!(
            "dictation: audio_s={:.2} engine_ms={} cleanup_ms={} release_to_text_ms={} inject_ms={} outcome={:?} app={} chars={} detail={:?}",
            report.audio.as_secs_f64(),
            report.speech.as_millis(),
            report
                .cleanup
                .map(|d| d.as_millis().to_string())
                .unwrap_or_else(|| "-".into()),
            release_to_text
                .map(|ms| ms.to_string())
                .unwrap_or_else(|| "-".into()),
            report.insertion.as_millis(),
            report.outcome,
            report.app_name,
            report.text.chars().count(),
            report.detail
        );
        if std::env::var_os("CADENT_LOG_TEXT").is_some() {
            crate::info!("dictation: text={:?}", report.text);
        }
        for notice in &report.notices {
            self.toast("Cadent", notice, Tone::Warning);
        }
        self.learn_from(&report);
        self.note_landing();
        match report.outcome {
            Outcome::Empty | Outcome::Inserted | Outcome::Fallback => self.show_pill(State::Hidden, ""),
            Outcome::NotReady => {
                self.failure("Model loading");
                self.toast(
                    "Cadent — not ready yet",
                    "The speech model is still loading — try again in a moment.",
                    Tone::Information,
                );
            }
            Outcome::NotifyOnly => {
                self.failure("Not inserted");
                let why = if report.detail.is_empty() {
                    "This app can't receive synthetic input."
                } else {
                    &report.detail
                };
                self.toast(
                    "Cadent — nothing inserted",
                    &format!("{why} The transcript is in History."),
                    Tone::Warning,
                );
            }
            Outcome::Failed if report.stt_crashed => {
                self.ledger.set_fault(Fault::ModelFailed, true);
                self.failure("Dictation failed");
                self.toast(
                    "Cadent — speech engine crashed",
                    &format!("Nothing was transcribed. {}", report.detail),
                    Tone::Warning,
                );
            }
            Outcome::Failed => {
                self.failure("Insertion failed");
                let place = if report.on_clipboard {
                    "on your clipboard and in History"
                } else {
                    "in History"
                };
                self.toast(
                    "Cadent — insertion failed",
                    &format!("The transcript is {place}."),
                    Tone::Warning,
                );
            }
        }
        self.refresh();
    }

    /// Typing failed in an app and the paste that followed worked: remember
    /// to paste there, in memory for the next dictation and in `config.json`
    /// for the next run. Only Windows learns: elsewhere a typing failure
    /// cannot be told from a success (ADR 0001).
    fn learn_from(&mut self, report: &Report) {
        if report.outcome != Outcome::Fallback || !report.typing_failed || !cfg!(windows) {
            return;
        }
        let learned = {
            let mut overrides = self.overrides.lock().unwrap();
            let Some(learned) = learn_override(&report.app_name, &overrides) else {
                return;
            };
            overrides.push(learned.clone());
            self.cfg.app_overrides = overrides.clone();
            learned
        };
        self.store.set(&[("app_overrides", self.cfg.overrides_to_raw())]);
        self.toast(
            "Cadent — learned",
            &format!(
                "Pasting into {} from now on (typing failed there).",
                learned.process
            ),
            Tone::Information,
        );
    }

    /// The worker restarts itself on the CPU when its GPU run dies. Say so
    /// the first time the model is found somewhere new.
    fn note_landing(&mut self) {
        let now = self.engine.landed();
        let fell = matches!((&self.landed, &now), (Some(before), Some(after))
            if !before.backend.eq_ignore_ascii_case("cpu") && after.backend.eq_ignore_ascii_case("cpu"));
        if fell {
            self.toast(
                "Cadent",
                "Speech engine restarted on CPU — dictate away.",
                Tone::Information,
            );
        }
        if now.is_some() {
            self.landed = now;
        }
    }

    fn toggle_pause(&mut self) {
        self.cfg.paused = !self.cfg.paused;
        self.store.set(&[("paused", json!(self.cfg.paused))]);
        if self.cfg.paused {
            if self.recording_until.take().is_some() {
                let _ = self.microphone.stop();
            }
            self.show_pill(State::Hidden, "");
        }
        self.reconcile_cleanup();
        self.refresh();
    }

    /// The model lives only while cleanup is wanted: on, and not paused. This
    /// is the one place that decides, and it fetches the model first when it
    /// is one Cadent knows and the file is not there.
    fn reconcile_cleanup(&mut self) {
        if !(self.cfg.cleanup_mode && !self.cfg.paused) {
            self.cleanup.set_wanted(false);
            return;
        }
        let model = PathBuf::from(&self.cfg.llm_model_path);
        if model.is_file() {
            self.cleanup.set_wanted(true);
            return;
        }
        let name = model
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match models::known(&model) {
            None => {
                let detail = format!(
                    "'{name}' isn't a model Cadent can download, and there's no file at {}. Name a cleanup model in config.json, or put your own file there.",
                    model.display()
                );
                let _ = self.events.send(Event::Cleanup(Err(detail)));
            }
            Some(_) if self.fetching.is_some() => self.cleanup_waits = true,
            Some(known) => {
                self.toast(
                    "Cadent — one-time model download",
                    &format!(
                        "Downloading cleanup model '{name}' ({}) from Hugging Face. This is the only network activity Cadent performs. Dictation stays raw until it finishes.",
                        megabytes(known.size)
                    ),
                    Tone::Information,
                );
                self.fetch(CLEANUP_MODEL, known, model);
            }
        }
    }

    fn toggle_cleanup(&mut self, announce: bool) {
        self.cfg.cleanup_mode = !self.cfg.cleanup_mode;
        self.store.set(&[("cleanup_mode", json!(self.cfg.cleanup_mode))]);
        if !self.cfg.cleanup_mode {
            self.ledger.set_fault(Fault::CleanupFailed, false);
        }
        self.reconcile_cleanup();
        if announce {
            self.toast(
                "Cadent",
                if self.cfg.cleanup_mode {
                    "Cleanup on — transcripts are polished."
                } else {
                    "Cleanup off — raw transcripts."
                },
                Tone::Information,
            );
        }
        self.refresh();
    }

    fn toggle_autostart(&mut self) {
        let Some(autostart) = &self.autostart else {
            return;
        };
        let wanted = !autostart.is_enabled();
        match autostart.set_enabled(wanted) {
            Ok(()) => {
                self.cfg.autostart = wanted;
                self.store.set(&[("autostart", json!(wanted))]);
            }
            Err(e) => self.toast("Cadent", &e, Tone::Warning),
        }
        self.refresh();
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Quit | Event::Tray(Command::Quit) => return false,
            Event::Tray(Command::TogglePause) => self.toggle_pause(),
            Event::Tray(Command::ToggleCleanup) => self.toggle_cleanup(false),
            Event::CleanupTap => self.toggle_cleanup(true),
            Event::Cleanup(Ok((landing, load))) => {
                crate::info!(
                    "cleanup: ready on {} in {} ms",
                    landing.as_str(),
                    load.as_millis()
                );
                self.ledger.set_fault(Fault::CleanupFailed, false);
                self.toast("Cadent", "Cleanup ready — it's running now.", Tone::Information);
                self.refresh();
            }
            Event::Cleanup(Err(detail)) => {
                crate::warn!("cleanup: {detail}");
                self.ledger.set_fault(Fault::CleanupFailed, true);
                let short: String = detail.chars().take(160).collect();
                self.toast(
                    "Cadent — cleanup unavailable",
                    &format!("Cleanup model failed to load: {short} Dictation continues raw; toggle cleanup to retry."),
                    Tone::Warning,
                );
                self.refresh();
            }
            Event::Tray(Command::ToggleAutostart) => self.toggle_autostart(),
            Event::Tray(Command::CancelDownload) => {
                if let Some(fetching) = &self.fetching {
                    crate::info!("download: stopping the {}", fetching.what);
                    fetching.canceller.cancel();
                }
            }
            Event::Tray(Command::AskPermission) => {}
            Event::Speech(Ok(())) => {
                self.speech_ready = true;
                self.ledger.set_fault(Fault::ModelFailed, false);
                self.landed = self.engine.landed();
                self.refresh();
            }
            Event::Speech(Err(e)) => {
                crate::warn!("speech: {e}");
                self.ledger.set_fault(Fault::ModelFailed, true);
                self.toast("Cadent — speech model failed to load", &e, Tone::Warning);
                self.refresh();
            }
            Event::Cleaning => self.show_pill(State::Cleaning, ""),
            Event::Report(report, released) => self.report(*report, released),
            Event::Download(what, reading) => {
                if self.fetching.as_ref().is_some_and(|f| !f.reported) {
                    crate::info!(
                        "download: {what} starting at {} of {} bytes",
                        reading.done,
                        reading.total
                    );
                }
                if let Some(fetching) = &mut self.fetching {
                    fetching.reported = true;
                }
                self.ledger
                    .set_activity(Some(Ledger::download(what, reading.percent())));
                self.refresh();
            }
            Event::Downloaded(what, outcome) => {
                self.downloaded(what, outcome);
                self.refresh();
            }
            Event::Chord(Action::MaskMenu, _) => {}
            Event::Chord(Action::Start, _) => self.start(),
            Event::Chord(Action::Discard, _) => self.discard(),
            Event::Chord(Action::Stop, released) => self.stop(released),
        }
        true
    }

    /// How long the loop may sleep before something it owns comes due.
    fn next_wake(&self, poll: Duration) -> Duration {
        let now = Instant::now();
        [self.pill_due, self.recording_until]
            .into_iter()
            .flatten()
            .map(|due| due.saturating_duration_since(now))
            .fold(poll, Duration::min)
    }
}

fn empty_report() -> Report {
    Report {
        text: String::new(),
        outcome: Outcome::Empty,
        on_clipboard: false,
        detail: String::new(),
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

pub fn run() -> i32 {
    platform::host(run_loop)
}

fn run_loop() -> i32 {
    let data_dir = config::data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    crate::log::init(&data_dir.join("cadent-rs.log"));
    if !platform::single_instance() {
        crate::info!("Cadent is already running; this copy is leaving");
        return 0;
    }
    platform::keep_full_speed();
    let (events, inbox) = channel::<Event>();
    watch_signals(events.clone());

    let platform = match platform::create(&data_dir) {
        Ok(platform) => platform,
        Err(e) => {
            crate::warn!("cannot start on this session: {e}");
            return 1;
        }
    };
    let caps = platform.capabilities.clone();
    for note in &caps.notes {
        crate::info!("platform: {note}");
    }
    let (store, cfg) = ConfigStore::open(&data_dir.join("config.json"), caps.default_strategy);
    snippets::ensure_example(&data_dir.join("snippets.json"));
    vocabulary::ensure_example(&data_dir.join("vocabulary.json"));

    let tray = {
        let (commands, tray_inbox) = channel::<Command>();
        let forward = events.clone();
        let _ = std::thread::Builder::new()
            .name("cadent-tray-commands".into())
            .spawn(move || {
                for command in tray_inbox {
                    if forward.send(Event::Tray(command)).is_err() {
                        return;
                    }
                }
            });
        Tray::spawn(platform.tray_ink_is_dark, commands)
    };

    let spec = speech::spec_for(&cfg, &data_dir);
    let speech_files: Vec<PathBuf> = std::iter::once(spec.path.clone())
        .chain(spec.cpu_path.clone())
        .collect();
    let idle = std::env::var("CADENT_IDLE_UNLOAD_S")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_secs)
        .unwrap_or(IDLE);
    let mut engine: Arc<dyn SpeechEngine> = Arc::new(WorkerEngine::new(spec, idle));
    if let Ok(texts) = std::env::var("CADENT_TEST_TEXT") {
        engine = Arc::new(Says {
            texts: texts.split('|').map(str::to_string).collect(),
            next: std::sync::atomic::AtomicUsize::new(0),
            inner: engine,
        });
    }

    let combo = platform::runnable_combo(&cfg.hotkey, &caps);
    if combo != cfg.hotkey {
        crate::info!(
            "hotkey: {:?} cannot be bound here; using {combo:?} for this run",
            cfg.hotkey
        );
    }
    let machine = match ChordStateMachine::new(
        &combo,
        Mode::parse(&cfg.hotkey_mode),
        cfg.min_hold_ms as f64 / 1000.0,
    ) {
        Ok(machine) => Mutex::new(machine),
        Err(e) => {
            crate::warn!("hotkey: {e}");
            return 1;
        }
    };
    let cleanup_combo = platform::runnable_combo(&cfg.cleanup_hotkey, &caps);
    let cleanup_tap = Mutex::new(
        TapChord::new(&cleanup_combo)
            .map_err(|e| crate::warn!("cleanup hotkey: {e}"))
            .ok(),
    );
    let epoch = Instant::now();
    let chord_events = Mutex::new(events.clone());
    let chord_keyboard = platform.keyboard.clone();
    let started = platform.hotkey_tap.start(
        &combo,
        Arc::new(move |key, down, injected| {
            let now = Instant::now();
            let actions = machine
                .lock()
                .unwrap()
                .on_event(key, down, injected, (now - epoch).as_secs_f64());
            let events = chord_events.lock().unwrap();
            for action in actions {
                if action == Action::MaskMenu {
                    chord_keyboard.send_mask_key();
                }
                let _ = events.send(Event::Chord(action, now));
            }
            let tapped = cleanup_tap
                .lock()
                .unwrap()
                .as_mut()
                .is_some_and(|tap| tap.on_event(key, down, injected));
            if tapped {
                let _ = events.send(Event::CleanupTap);
            }
        }),
    );
    if let Err(e) = &started {
        crate::warn!("hotkey: {e}");
    }
    crate::info!("hotkey: {combo} ({})", cfg.hotkey_mode);
    if std::env::var_os("CADENT_ASK_PERMISSION").is_some() {
        let tap = platform.hotkey_tap.clone();
        let _ = std::thread::Builder::new()
            .name("cadent-ask".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                tap.request_permission();
            });
    }

    let microphone = Microphone::new(&cfg);
    let overrides = Arc::new(Mutex::new(cfg.app_overrides.clone()));
    let keyboard: Arc<dyn Keyboard> = if std::env::var_os("CADENT_TEST_TYPING_FAILS").is_some() {
        Arc::new(TypingFails(platform.keyboard.clone()))
    } else {
        platform.keyboard.clone()
    };
    let injector = Learning {
        rules: overrides.clone(),
        default_strategy: match (&cfg.injection_method, caps.tier) {
            (Some(method), Tier::Whole) => method.clone(),
            (Some(method), _) if caps.injection_rungs.contains(&"paste") || method != "clipboard" => {
                method.clone()
            }
            _ => caps.default_strategy.to_string(),
        },
        capabilities: caps.clone(),
        keyboard,
        clipboard: platform.clipboard.clone(),
        focused_app: platform.focused_app.clone(),
    };
    let mut inserter: Arc<dyn Inserter> = Arc::new(injector);
    if let Ok(app) = std::env::var("CADENT_TEST_NO_INPUT") {
        inserter = Arc::new(Pretends {
            overrides: overrides.clone(),
            app,
        });
    }
    if let Ok(app) = std::env::var("CADENT_ONLY_APP") {
        inserter = Arc::new(OnlyInto { app, inner: inserter });
    }

    let history = cfg
        .history_enabled
        .then(|| History::open(&data_dir.join("history.db")))
        .and_then(|opened| opened.map_err(|e| crate::warn!("history: {e}")).ok());
    if let Some(history) = &history {
        if let Err(e) = history.prune(cfg.history_retention_days) {
            crate::warn!("history: {e}");
        }
    }
    let cleanup = Arc::new(CleanupSession::new(
        LoadRequest {
            model: PathBuf::from(&cfg.llm_model_path),
            runtime: cfg.llm_runtime.clone(),
            max_tokens: cfg.llm_max_tokens as u32,
            threads: speech::physical_cores() as u32,
        },
        Arc::new(Tells(events.clone())),
        data_dir.join("cadent-cleanup.log"),
    ));
    let pipeline = Arc::new(Pipeline {
        engine: engine.clone(),
        inserter,
        history,
        snippets_path: Some(data_dir.join("snippets.json")),
        vocab_path: Some(data_dir.join("vocabulary.json")),
        vocab_threshold: cfg.vocab_fuzzy_threshold,
        vocab_threshold_short: cfg.vocab_fuzzy_threshold_short,
        cleaner: Some(cleanup.clone()),
    });

    if let Some(pill) = &platform.pill {
        pill.set_level(microphone.level());
        pill.set_theme(&cfg.theme);
        pill.place(
            cfg.overlay_position_custom
                .then_some((cfg.overlay_anchor_x, cfg.overlay_anchor_y)),
        );
    }

    let mut ledger = Ledger::default();
    ledger.set_fault(Fault::ConfigUnreadable, !store.readable);
    let hotkey_ok = started.is_ok() && caps.hotkey_available;
    ledger.set_fault(Fault::HotkeyUnavailable, !hotkey_ok);
    let poll = caps.health_poll;
    let mut app = App {
        policy: Policy::new(cfg.show_overlay),
        data_dir,
        cfg,
        store,
        events,
        tray,
        ledger,
        pill: platform.pill.clone(),
        pill_due: None,
        microphone,
        engine: engine.clone(),
        pipeline,
        overrides,
        cleanup: cleanup.clone(),
        cleanup_waits: false,
        autostart: platform::autostart(),
        recording_until: None,
        speech_ready: false,
        speech_files,
        fetching: None,
        landed: None,
        hotkey_ok,
        permission_poll: caps.health_poll <= platform::HEALTH_POLL,
        focused_app: platform.focused_app.clone(),
    };
    crate::info!(
        "data: {} (hotkey {})",
        app.data_dir.display(),
        if app.hotkey_ok { "bound" } else { "unavailable" }
    );
    app.refresh();
    app.ensure_speech();
    app.reconcile_cleanup();
    app.refresh();

    loop {
        let event = match inbox.recv_timeout(app.next_wake(poll)) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => {
                app.pill_timer();
                app.max_utterance();
                if app.permission_poll {
                    app.refresh();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if matches!(event, Event::Tray(Command::AskPermission)) {
            platform.hotkey_tap.request_permission();
        }
        if !app.handle(event) {
            break;
        }
        app.pill_timer();
        app.max_utterance();
    }
    crate::info!("quitting");
    if let Some(fetching) = &app.fetching {
        fetching.canceller.cancel();
    }
    if let Some(pill) = &app.pill {
        pill.show_frame(&pill::Frame::hidden());
    }
    cleanup.release();
    engine.release();
    0
}
