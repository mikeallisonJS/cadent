//! The resident process: tray, hotkey, microphone, speech and injection, in
//! one loop. `cadent/app.py` without its windows.
//!
//! The loop owns every decision and does none of the slow work. A dictation
//! is transcribed, corrected, cleaned and inserted on a thread of its own and
//! comes back as a report; a model download and a model load do the same.

use crate::audio::{Level, Recorder, Trouble};
use crate::chord::{Action, ChordStateMachine, Mode, TapChord};
use crate::cleanup_server::{CleanupSession, Landing, Listener, LoadRequest};
use crate::config::{self, Config};
use crate::fetch::{Canceller, Download, Failure, Progress};
use crate::history::History;
use crate::inject::{learn_override, InjectionResult, Injector, Outcome as Inserted};
use crate::ledger::{Fault, Ledger};
use crate::link::{Standing, ToResident, ToWindow, Window};
use crate::pill::{self, Policy, State};
use crate::pipeline::{Inserter, Outcome, Pipeline, Report};
use crate::platform::{
    self, Autostart, Capabilities, Clipboard, FocusedApp, HotkeyTap, Keyboard, Pill, Tier,
};
use crate::speech::session::{WorkerEngine, IDLE};
use crate::speech::{self, Landed, SpeechEngine, SAMPLE_RATE};
use crate::store::ConfigStore;
use crate::tray::{Command, Tone, Tray};
use crate::uihost::{self, Host, Opened};
use crate::{facts, models, snippets, vocabulary};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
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
    /// What a window said, or `None` when it has gone.
    Window(Window, Option<ToResident>),
    /// A key from the tap, while a window has asked to hear them.
    Captured(u32, bool),
    /// Cadent was started a second time.
    Show,
    /// "About Cadent…" in the tray: the settings window on its About page.
    /// Not a tray command, because every tray matches those exhaustively
    /// and only the Windows menu has this entry so far.
    #[cfg_attr(not(windows), allow(dead_code))]
    About,
    /// A notification was clicked. Windows says so, and Linux where the
    /// desktop's notification service has actions.
    #[cfg_attr(not(windows), allow(dead_code))]
    NoticeClicked,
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

/// A signal the system ignores by default is thrown away as it arrives, even
/// while it is blocked, unless it has a handler. This one is never run: the
/// signal stays blocked, and `sigwait` takes it.
#[cfg(unix)]
extern "C" fn taken_by_sigwait(_signal: libc::c_int) {}

/// SIGTERM and SIGINT end the loop cleanly, so the worker closes its model.
/// With `CADENT_TEST_SIGNALS` set, SIGUSR1 and SIGUSR2 stand in for the
/// hotkey going down and up, which is how the bench drives a dictation, and
/// SIGWINCH, SIGURG and SIGIO for the tray's cleanup, pause and login items,
/// SIGXCPU, SIGVTALRM and SIGPROF for its settings, history and setup, and
/// SIGXFSZ for its cancel download.
#[cfg(unix)]
fn watch_signals(events: Sender<Event>) {
    let test_signals = std::env::var_os("CADENT_TEST_SIGNALS").is_some();
    let mut wanted = vec![libc::SIGTERM, libc::SIGINT];
    #[cfg(target_os = "macos")]
    {
        let show = platform::darwin::login::SHOW_SIGNAL;
        unsafe {
            libc::signal(
                show,
                taken_by_sigwait as extern "C" fn(libc::c_int) as libc::sighandler_t,
            )
        };
        wanted.extend([show, platform::darwin::login::ABOUT_SIGNAL]);
    }
    if test_signals {
        let menu_stand_ins = [
            libc::SIGWINCH,
            libc::SIGURG,
            libc::SIGIO,
            libc::SIGVTALRM,
            libc::SIGPROF,
            libc::SIGXCPU,
            libc::SIGXFSZ,
        ];
        for signal in menu_stand_ins {
            unsafe {
                libc::signal(
                    signal,
                    taken_by_sigwait as extern "C" fn(libc::c_int) as libc::sighandler_t,
                )
            };
        }
        wanted.extend([libc::SIGUSR1, libc::SIGUSR2]);
        wanted.extend(menu_stand_ins);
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
                libc::SIGWINCH => Event::Tray(Command::ToggleCleanup),
                libc::SIGURG => Event::Tray(Command::TogglePause),
                libc::SIGIO => Event::Tray(Command::ToggleAutostart),
                libc::SIGXCPU => Event::Tray(Command::OpenSettings),
                libc::SIGVTALRM => Event::Tray(Command::OpenHistory),
                libc::SIGPROF => Event::Tray(Command::RunSetup),
                libc::SIGXFSZ => Event::Tray(Command::CancelDownload),
                #[cfg(target_os = "macos")]
                platform::darwin::login::SHOW_SIGNAL => Event::Show,
                #[cfg(target_os = "macos")]
                platform::darwin::login::ABOUT_SIGNAL => Event::About,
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
                    Signal::Settings => Event::Tray(Command::OpenSettings),
                    Signal::History => Event::Tray(Command::OpenHistory),
                    Signal::Show => Event::Show,
                    Signal::About => Event::About,
                    Signal::Notice => Event::NoticeClicked,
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

    /// What opening the microphone ran into for the dictation just stopped.
    /// `CADENT_TEST_MIC_WILL_NOT_OPEN` stands in for a microphone the system
    /// refuses, with its value as the system's reason.
    fn trouble(&self) -> Option<Trouble> {
        if let Some(reason) = std::env::var_os("CADENT_TEST_MIC_WILL_NOT_OPEN") {
            return Some(Trouble::WouldNotOpen(reason.to_string_lossy().into_owned()));
        }
        match &self.fake {
            Some(_) => None,
            None => self.recorder.trouble(),
        }
    }

    fn stop(&self) -> Vec<f32> {
        if std::env::var_os("CADENT_TEST_MIC_WILL_NOT_OPEN").is_some() {
            self.recorder.level().set(0.0);
            return Vec::new();
        }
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

/// Starts a window with the session as it stands at that moment. What a
/// session lets Cadent do is fixed at start, but for one thing: on Linux a
/// tray host can start after Cadent and can go away, and a window opened
/// without one carries Pause and Quit itself.
struct AsTheSessionIs {
    session: facts::Session,
    executable: PathBuf,
    data_dir: PathBuf,
    from_window: uihost::FromWindow,
}

impl uihost::Launcher for AsTheSessionIs {
    fn launch(&self, window: Window, pane: &str) -> Result<Box<dyn uihost::Open>, String> {
        let mut session = self.session.clone();
        session.tray_available = platform::tray_host_present();
        uihost::Processes {
            executable: self.executable.clone(),
            data_dir: self.data_dir.clone(),
            session: session.to_argument(),
            from_window: self.from_window.clone(),
        }
        .launch(window, pane)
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

/// The speech engine in use, which a change of model swaps for another
/// while everything that holds it carries on holding this.
struct CurrentEngine(RwLock<Arc<dyn SpeechEngine>>);

impl CurrentEngine {
    fn now(&self) -> Arc<dyn SpeechEngine> {
        self.0.read().unwrap().clone()
    }

    fn replace(&self, engine: Arc<dyn SpeechEngine>) {
        let before = std::mem::replace(&mut *self.0.write().unwrap(), engine);
        before.release();
    }
}

impl SpeechEngine for CurrentEngine {
    fn prepare(&self) {
        self.now().prepare();
    }
    fn transcribe(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        self.now().transcribe(pcm, vocabulary)
    }
    fn landed(&self) -> Option<Landed> {
        self.now().landed()
    }
    fn release(&self) {
        self.now().release();
    }
}

/// What the hotkey tap's thread reads for every key: the two chords, and
/// whether a window has asked for the keys instead. The loop replaces the
/// chords when the settings change; the tap never restarts for that.
pub struct Hotkeys {
    machine: Mutex<ChordStateMachine>,
    cleanup: Mutex<Option<TapChord>>,
    capturing: AtomicBool,
}

/// What a key did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A window is recording a chord: the key is its, and no chord fires.
    Captured(u32, bool),
    Chords {
        actions: Vec<Action>,
        cleanup_tapped: bool,
    },
}

impl Hotkeys {
    pub fn new(cfg: &Config, caps: &Capabilities) -> Result<Hotkeys, String> {
        let (machine, cleanup) = Hotkeys::chords(cfg, caps)?;
        Ok(Hotkeys {
            machine: Mutex::new(machine),
            cleanup: Mutex::new(cleanup),
            capturing: AtomicBool::new(false),
        })
    }

    fn chords(cfg: &Config, caps: &Capabilities) -> Result<(ChordStateMachine, Option<TapChord>), String> {
        let machine = ChordStateMachine::new(
            &platform::runnable_combo(&cfg.hotkey, caps),
            Mode::parse(&cfg.hotkey_mode),
            cfg.min_hold_ms as f64 / 1000.0,
        )?;
        let cleanup = TapChord::new(&platform::runnable_cleanup_combo(&cfg.cleanup_hotkey, caps))
            .map_err(|e| crate::warn!("cleanup hotkey: {e}"))
            .ok();
        Ok((machine, cleanup))
    }

    /// Listen for what this config asks for. A chord that cannot be parsed
    /// leaves the one in use as it is.
    pub fn rebind(&self, cfg: &Config, caps: &Capabilities) -> Result<(), String> {
        let (machine, cleanup) = Hotkeys::chords(cfg, caps)?;
        *self.machine.lock().unwrap() = machine;
        *self.cleanup.lock().unwrap() = cleanup;
        Ok(())
    }

    pub fn capture(&self, on: bool) {
        self.capturing.store(on, Ordering::SeqCst);
    }

    pub fn on_key(&self, key: u32, down: bool, injected: bool, now: f64) -> Heard {
        if self.capturing.load(Ordering::SeqCst) {
            return if injected {
                Heard::Chords {
                    actions: Vec::new(),
                    cleanup_tapped: false,
                }
            } else {
                Heard::Captured(key, down)
            };
        }
        let actions = self.machine.lock().unwrap().on_event(key, down, injected, now);
        let cleanup_tapped = self
            .cleanup
            .lock()
            .unwrap()
            .as_mut()
            .is_some_and(|tap| tap.on_event(key, down, injected));
        Heard::Chords {
            actions,
            cleanup_tapped,
        }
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
    microphone_said_missing: Option<String>,
    focused_app: Arc<dyn FocusedApp>,
    caps: Capabilities,
    hotkey_tap: Arc<dyn HotkeyTap>,
    hotkeys: Arc<Hotkeys>,
    speech: Arc<CurrentEngine>,
    idle: Duration,
    windows: Host,
    /// The wizard has still to be finished: no model is fetched unasked,
    /// and nothing is dictated until the wizard has fetched one.
    setup_owed: bool,
    pill_preview: bool,
    /// Where a click on the notification now showing leads, if anywhere.
    notice_leads_to: std::cell::RefCell<Option<String>>,
    /// When to say that the desktop's permission is still owed, once.
    permission_notice_due: Option<Instant>,
}

/// What changed between two readings of `config.json`, by what has to be
/// restarted for it. `cadent/settings.py`'s field-to-engine table, asked of
/// two configs instead of one field name.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changes {
    pub hotkeys: bool,
    pub microphone: bool,
    pub speech: bool,
    pub cleanup_model: bool,
    pub cleanup_wanted: bool,
    pub overrides: bool,
    pub overlay: bool,
    pub theme: bool,
    pub retention: bool,
    pub autostart: bool,
    pub paused: bool,
}

pub fn changes(before: &Config, after: &Config) -> Changes {
    Changes {
        hotkeys: before.hotkey != after.hotkey
            || before.hotkey_mode != after.hotkey_mode
            || before.cleanup_hotkey != after.cleanup_hotkey
            || before.min_hold_ms != after.min_hold_ms,
        microphone: before.input_device != after.input_device
            || before.max_utterance_seconds != after.max_utterance_seconds,
        speech: before.stt_engine != after.stt_engine
            || before.stt_model != after.stt_model
            || before.stt_device != after.stt_device,
        cleanup_model: before.llm_model_path != after.llm_model_path
            || before.llm_runtime != after.llm_runtime
            || before.llm_max_tokens != after.llm_max_tokens,
        cleanup_wanted: before.cleanup_mode != after.cleanup_mode || before.paused != after.paused,
        overrides: before.app_overrides != after.app_overrides
            || before.injection_method != after.injection_method,
        overlay: before.show_overlay != after.show_overlay
            || before.overlay_position_custom != after.overlay_position_custom
            || before.overlay_anchor_x != after.overlay_anchor_x
            || before.overlay_anchor_y != after.overlay_anchor_y,
        theme: before.theme != after.theme,
        retention: before.history_retention_days != after.history_retention_days,
        autostart: before.autostart != after.autostart,
        paused: before.paused != after.paused,
    }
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
        self.notice_leads_to.replace(None);
        self.tray.notify(title, body, tone);
    }

    /// A notification that leads somewhere: clicking it opens the settings
    /// window on `pane`. It is the last notification's pane that a click
    /// opens, so a later one that leads nowhere takes this away.
    fn toast_leading_to(&self, pane: &str, title: &str, body: &str, tone: Tone) {
        self.toast(title, body, tone);
        self.notice_leads_to.replace(Some(pane.to_string()));
    }

    /// A start with setup already finished has no wizard to ask the desktop
    /// for its permission, which is how settings brought from today's Cadent
    /// arrive: that app's grant is under its own id and does not come with
    /// them. So a permission still owed a few seconds after the start is
    /// said once, in a notice that leads to Settings, where the banner asks.
    fn say_permission_owed(&mut self) {
        if !self
            .permission_notice_due
            .is_some_and(|due| Instant::now() >= due)
        {
            return;
        }
        self.permission_notice_due = None;
        if self.hotkey_ok && !self.focused_app.permission_granted() {
            crate::info!("permission: still owed after the start; said so");
            self.toast_leading_to("general", PERMISSION_OWED.0, PERMISSION_OWED.1, Tone::Warning);
        }
    }

    fn standing(&self) -> Standing {
        Standing {
            speech_ready: self.speech_ready,
            downloading: self.fetching.as_ref().map(|f| f.what.to_string()),
            permission_granted: !self.permission_poll || self.focused_app.permission_granted(),
            autostart: self.autostart.as_ref().is_some_and(|a| a.is_enabled()),
        }
    }

    fn open_window(&mut self, window: Window, pane: &str) {
        match self.windows.open(window, pane) {
            Opened::Started => {
                crate::info!("window: {} opening", window.as_str());
                let standing = ToWindow::Standing(self.standing());
                self.windows.tell(window, &standing);
            }
            Opened::Raised => crate::info!("window: {} raised", window.as_str()),
            Opened::Failed(e) => {
                crate::warn!("window: {e}");
                self.toast("Cadent", &e, Tone::Warning);
            }
        }
    }

    /// The first run: no model on disk and the wizard never finished. The
    /// wizard opens instead of a download starting by itself. Where the
    /// windows are not installed, Cadent sets itself up as it did before
    /// there were any.
    /// The chosen microphone was not there and the default one recorded in
    /// its place. Said once for as long as that lasts, and again if it
    /// comes back and goes; the choice itself is kept for when it returns.
    fn say_the_microphone_stood_in(&mut self, missing: Option<String>) {
        if missing == self.microphone_said_missing {
            return;
        }
        if let Some(name) = &missing {
            self.toast_leading_to(
                "general",
                "Cadent — microphone not connected",
                &missing_microphone_words(name),
                Tone::Warning,
            );
        }
        self.microphone_said_missing = missing;
    }

    /// A start with setup finished and the permission missing: nothing can
    /// be typed, and no wizard is coming to say so. That is every first
    /// start of this app for somebody whose settings came from Cadent, and
    /// any start after macOS took the grant back. The settings window opens
    /// with its banner, whose button leads to the grant, and a notice says
    /// the same; the tray's mark and its menu item say it for as long as it
    /// lasts.
    fn lead_to_the_permission(&mut self) {
        if !cfg!(target_os = "macos") {
            return;
        }
        let permission = facts::ACCESSIBILITY;
        if !self.permission_poll || self.focused_app.permission_granted() {
            return;
        }
        crate::warn!("permission: {} is missing at start", permission.name);
        self.toast_leading_to(
            "general",
            "Cadent — permission needed",
            permission.banner,
            Tone::Warning,
        );
        if uihost::window_executable().is_file() {
            self.open_window(Window::Settings, "general");
        }
    }

    fn needs_setup(&self) -> bool {
        !self.cfg.setup_complete
            && !self.speech_files.iter().any(|file| file.is_file())
            && uihost::window_executable().is_file()
    }

    fn set_setup_owed(&mut self, owed: bool) {
        self.setup_owed = owed;
        self.ledger.set_fault(Fault::SetupUnfinished, owed);
    }

    fn window_said(&mut self, window: Window, message: Option<ToResident>) {
        let Some(message) = message else {
            crate::info!("window: {} closed", window.as_str());
            self.windows.closed(window);
            if window == Window::Settings {
                self.capture(false);
                self.preview_pill(false, None);
            }
            return;
        };
        match message {
            ToResident::Shown => crate::info!("window: {} shown", window.as_str()),
            ToResident::Changed => {
                self.reload_config();
                self.windows.tell_others(window, &ToWindow::Changed);
            }
            ToResident::Capture { on } => self.capture(on),
            ToResident::Download => {
                self.ledger.set_fault(Fault::ModelFailed, false);
                if self.fetching.is_none() {
                    self.ensure_speech();
                }
            }
            ToResident::CancelDownload => match &self.fetching {
                Some(fetching) => fetching.canceller.cancel(),
                None => self.windows.tell_all(&ToWindow::Downloaded {
                    what: SPEECH_MODEL.into(),
                    ok: false,
                    cancelled: true,
                    detail: String::new(),
                }),
            },
            ToResident::Open { window, pane } => self.open_window(window, &pane),
            ToResident::ListApps => {
                let apps = self.focused_app.running_apps();
                self.windows.tell(window, &ToWindow::Apps { apps });
            }
            ToResident::AskPermission => self.hotkey_tap.request_permission(),
            ToResident::PreviewPill { on, at } => self.preview_pill(on, at),
            ToResident::Quit => {
                let _ = self.events.send(Event::Quit);
            }
            ToResident::SetupFinished { complete } => {
                crate::info!("setup: finished, complete={complete}");
                self.set_setup_owed(!complete);
                if complete {
                    self.cfg.setup_complete = true;
                    self.store.set(&[("setup_complete", json!(true))]);
                    if !self.speech_ready && self.fetching.is_none() {
                        self.ensure_speech();
                    }
                    self.reconcile_cleanup();
                }
            }
        }
        self.refresh();
    }

    /// Hand the tap's keys to the settings window, or take them back. No
    /// chord fires while they are handed over, and a dictation under way is
    /// dropped rather than left running with nothing to end it.
    fn capture(&mut self, on: bool) {
        if on {
            self.discard();
        } else if let Err(e) = self.hotkeys.rebind(&self.cfg, &self.caps) {
            crate::warn!("hotkey: {e}");
        }
        self.hotkeys.capture(on);
    }

    /// Show the pill while the user is moving it, where they have it now.
    /// Nothing is written: the place is the config's again once this ends.
    fn preview_pill(&mut self, on: bool, at: Option<(f64, f64)>) {
        if !on && !self.pill_preview {
            return;
        }
        self.pill_preview = on;
        let configured = self
            .cfg
            .overlay_position_custom
            .then_some((self.cfg.overlay_anchor_x, self.cfg.overlay_anchor_y));
        if let Some(pill) = &self.pill {
            if on {
                pill.place(at.or(configured));
                pill.show_frame(&pill::frame(State::Recording, self.cfg.cleanup_mode, ""));
            } else {
                pill.place(configured);
                if self.recording_until.is_none() {
                    pill.show_frame(&pill::Frame::hidden());
                }
            }
        }
    }

    /// `config.json` was written by a window: read it again and restart only
    /// what the difference touches. Nothing here needs Cadent restarted.
    fn reload_config(&mut self) {
        let (store, after) =
            ConfigStore::open(&self.data_dir.join("config.json"), self.caps.default_strategy);
        self.ledger.set_fault(Fault::ConfigUnreadable, !store.readable);
        if !store.readable {
            self.store = store;
            return;
        }
        let before = std::mem::replace(&mut self.cfg, after);
        self.store = store;
        let changed = changes(&before, &self.cfg);
        crate::info!("config: read again: {changed:?}");
        if changed.hotkeys {
            self.rebind_hotkeys(&before);
        }
        if changed.microphone {
            self.discard();
            self.microphone = Microphone::new(&self.cfg);
            if let Some(pill) = &self.pill {
                pill.set_level(self.microphone.level());
            }
        }
        if changed.speech {
            self.reload_speech();
        }
        self.cleanup.set_min_kept(self.cfg.cleanup_min_kept);
        if changed.cleanup_model {
            self.ledger.set_fault(Fault::CleanupFailed, false);
            self.cleanup.set_request(LoadRequest {
                model: PathBuf::from(&self.cfg.llm_model_path),
                runtime: self.cfg.llm_runtime.clone(),
                max_tokens: self.cfg.llm_max_tokens as u32,
                threads: speech::physical_cores() as u32,
            });
        }
        if changed.paused && self.cfg.paused {
            if self.recording_until.take().is_some() {
                let _ = self.microphone.stop();
                self.windows.tell_all(&ToWindow::Recording { on: false });
            }
            self.show_pill(State::Hidden, "");
        }
        if changed.cleanup_wanted || changed.cleanup_model {
            if !self.cfg.cleanup_mode {
                self.ledger.set_fault(Fault::CleanupFailed, false);
            }
            self.reconcile_cleanup();
        }
        if changed.overrides {
            *self.overrides.lock().unwrap() = self.cfg.app_overrides.clone();
        }
        if changed.overlay {
            self.policy = Policy::new(self.cfg.show_overlay);
        }
        if let Some(pill) = &self.pill {
            if changed.theme {
                pill.set_theme(&self.cfg.theme);
            }
            if changed.overlay {
                pill.place(
                    self.cfg
                        .overlay_position_custom
                        .then_some((self.cfg.overlay_anchor_x, self.cfg.overlay_anchor_y)),
                );
                if self.pill_preview {
                    pill.show_frame(&pill::frame(State::Recording, self.cfg.cleanup_mode, ""));
                }
            }
        }
        if changed.retention {
            if let Err(e) = History::open(&self.data_dir.join("history.db"))
                .and_then(|history| history.prune(self.cfg.history_retention_days))
            {
                crate::warn!("history: {e}");
            }
        }
        if changed.autostart {
            if let Some(autostart) = &self.autostart {
                if autostart.is_enabled() != self.cfg.autostart {
                    if let Err(e) = autostart.set_enabled(self.cfg.autostart) {
                        self.toast("Cadent", &e, Tone::Warning);
                    }
                }
            }
        }
    }

    /// Listen for the chords the config now names. The tap itself is asked
    /// too, for a desktop that owns the binding; one that hears every key
    /// has nothing to do.
    fn rebind_hotkeys(&mut self, before: &Config) {
        self.discard();
        let combo = platform::runnable_combo(&self.cfg.hotkey, &self.caps);
        let outcome = self
            .hotkeys
            .rebind(&self.cfg, &self.caps)
            .and_then(|()| self.hotkey_tap.rebind(&combo));
        match outcome {
            Ok(()) => {
                crate::info!("hotkey: now {combo} ({})", self.cfg.hotkey_mode);
                let hears_every_key = self.caps.tier == Tier::Whole;
                let never = [&self.cfg.hotkey, &self.cfg.cleanup_hotkey]
                    .into_iter()
                    .find_map(|chord| platform::chord_never_fires(chord));
                if let (true, Some(reason)) = (hears_every_key, never) {
                    crate::warn!("hotkey: {reason}");
                    self.toast("Cadent", reason, Tone::Warning);
                }
            }
            Err(e) => {
                crate::warn!("hotkey: {e}; keeping {}", before.hotkey);
                self.toast(
                    "Cadent",
                    &format!("That hotkey can't be used here: {e}"),
                    Tone::Warning,
                );
            }
        }
    }

    /// Another model or runtime: a new worker takes the old one's place,
    /// after whatever it needs has been fetched.
    fn reload_speech(&mut self) {
        let spec = speech::spec_for(&self.cfg, &self.data_dir);
        self.speech_files = std::iter::once(spec.path.clone())
            .chain(spec.cpu_path.clone())
            .collect();
        self.speech_ready = false;
        self.landed = None;
        self.ledger.set_fault(Fault::ModelFailed, false);
        self.speech.replace(Arc::new(WorkerEngine::new(spec, self.idle)));
        if self.setup_owed {
            return;
        }
        if let Some(fetching) = &self.fetching {
            if fetching.what == SPEECH_MODEL {
                fetching.canceller.cancel();
                return;
            }
        }
        self.ensure_speech();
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
        let setup_owed = self.setup_owed;
        if self.windows.any_open() {
            let standing = ToWindow::Standing(self.standing());
            self.windows.tell_all(&standing);
        }
        self.tray.update(move |view| {
            view.setup_owed = setup_owed;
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
        if self.pill_preview && !frame.visible() {
            return;
        }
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
        let stale = what == SPEECH_MODEL
            && file
                .as_ref()
                .is_some_and(|file| !self.speech_files.contains(file));
        if stale {
            crate::info!("download: the speech model changed while one was being fetched");
            self.ensure_speech();
            return;
        }
        let more_to_fetch =
            what == SPEECH_MODEL && outcome.is_ok() && self.speech_files.iter().any(|file| !file.is_file());
        if !more_to_fetch {
            self.windows.tell_all(&ToWindow::Downloaded {
                what: what.to_string(),
                ok: outcome.is_ok(),
                cancelled: matches!(outcome, Err(Failure::Cancelled)),
                detail: outcome.as_ref().err().map(|e| e.to_string()).unwrap_or_default(),
            });
        }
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
        // Until the wizard has a model there is nothing to dictate with.
        // Once it has, the hotkey works, so its hotkey page can be tried.
        if self.setup_owed && !self.speech_ready {
            self.toast(
                "Cadent — setup isn't finished",
                "Pick 'Finish setup…' from the tray menu to choose a speech model. Dictation is off until then.",
                Tone::Information,
            );
            return;
        }
        if self.cfg.paused {
            self.show_pill(State::Paused, "");
            return;
        }
        if self.recording_until.is_some() {
            return;
        }
        self.windows.tell_all(&ToWindow::Recording { on: true });
        self.microphone.start();
        self.engine.prepare();
        self.pipeline.prepare();
        self.recording_until =
            Some(Instant::now() + Duration::from_secs(self.cfg.max_utterance_seconds as u64));
        self.show_pill(State::Recording, "");
        self.tell_wizard("Recording");
    }

    fn discard(&mut self) {
        if self.recording_until.take().is_some() {
            let _ = self.microphone.stop();
            self.windows.tell_all(&ToWindow::Recording { on: false });
            self.pipeline.rest();
            self.show_pill(State::Cancelled, "");
        }
    }

    fn stop(&mut self, released: Instant) {
        if self.recording_until.take().is_none() {
            return;
        }
        let audio = self.microphone.stop();
        self.windows.tell_all(&ToWindow::Recording { on: false });
        self.say_the_microphone_stood_in(crate::audio::microphone_stood_in_for());
        if let Some(Trouble::WouldNotOpen(why)) = self.microphone.trouble() {
            self.failure("Dictation failed");
            self.toast(
                "Cadent — dictation failed",
                &would_not_open(&why, cfg!(windows)),
                Tone::Warning,
            );
            self.tell_wizard("The microphone could not be opened");
            self.refresh();
            return;
        }
        if let Some(hint) = dead_microphone_hint(&audio, silence_hint()) {
            crate::warn!("audio: the recording is all zeros");
            self.failure("Nothing heard");
            self.toast("Cadent — dictation failed", hint, Tone::Warning);
            self.tell_wizard("Nothing heard — check Microphone permission");
            self.refresh();
            return;
        }
        self.show_pill(State::Transcribing, "");
        self.tell_wizard("Transcribing");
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
        self.pipeline.rest();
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
        self.windows.tell_all(&ToWindow::Dictated);
        match report.outcome {
            Outcome::Empty | Outcome::Inserted | Outcome::Fallback => {
                self.show_pill(State::Hidden, "");
                let words = report.text.split_whitespace().count();
                self.tell_wizard(&match words {
                    0 => "Nothing heard — try again".to_string(),
                    1 => "Inserted 1 word".to_string(),
                    n => format!("Inserted {n} words"),
                });
            }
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
    /// for the next run. Windows learns, and Linux on X11, where a typing
    /// failure can be detected (ADR 0007): elsewhere it cannot be told from
    /// a success (ADR 0001).
    fn learn_from(&mut self, report: &Report) {
        let learns = cfg!(windows) || (cfg!(target_os = "linux") && self.caps.tier == Tier::Whole);
        if report.outcome != Outcome::Fallback || !report.typing_failed || !learns {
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
        self.windows.tell_all(&ToWindow::Changed);
        self.toast_leading_to(
            &format!("overrides:{}", learned.process),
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

    /// What the wizard's last step says under the pill: its states, in
    /// words, since the pill itself is never read out.
    fn tell_wizard(&mut self, text: &str) {
        self.windows.tell(
            Window::Wizard,
            &ToWindow::Pill {
                text: text.to_string(),
            },
        );
    }

    fn toggle_pause(&mut self) {
        self.cfg.paused = !self.cfg.paused;
        self.store.set(&[("paused", json!(self.cfg.paused))]);
        self.windows.tell_all(&ToWindow::Changed);
        if self.cfg.paused {
            if self.recording_until.take().is_some() {
                let _ = self.microphone.stop();
                self.windows.tell_all(&ToWindow::Recording { on: false });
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
        self.windows.tell_all(&ToWindow::Changed);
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
                self.windows.tell_all(&ToWindow::Changed);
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
            Event::Tray(Command::OpenSettings) | Event::Show => self.open_window(Window::Settings, ""),
            Event::Tray(Command::OpenHistory) => self.open_window(Window::History, ""),
            Event::About => self.open_window(Window::Settings, "about"),
            Event::NoticeClicked => {
                if let Some(pane) = self.notice_leads_to.take() {
                    self.open_window(Window::Settings, &pane);
                }
            }
            Event::Tray(Command::RunSetup) => self.open_window(Window::Wizard, ""),
            Event::Window(window, message) => self.window_said(window, message),
            Event::Captured(keysym, down) => self
                .windows
                .tell(Window::Settings, &ToWindow::Key { keysym, down }),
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
                self.windows.tell_all(&ToWindow::Download {
                    what: what.to_string(),
                    done: reading.done,
                    total: reading.total,
                });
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
        [self.pill_due, self.recording_until, self.permission_notice_due]
            .into_iter()
            .flatten()
            .map(|due| due.saturating_duration_since(now))
            .fold(poll, Duration::min)
    }
}

fn missing_microphone_words(name: &str) -> String {
    format!("'{name}' isn't connected, so the default microphone was used. Cadent goes back to it when it returns.")
}

/// What to say of a recording that holds samples and every one is zero.
/// macOS gives exactly that to an app it has not let use the microphone,
/// and no error with it; a room, however quiet, is never all zeros. Today's
/// app says so on a Mac and nowhere else.
fn dead_microphone_hint(audio: &[f32], hint: Option<&'static str>) -> Option<&'static str> {
    hint.filter(|_| !audio.is_empty() && audio.iter().all(|sample| *sample == 0.0))
}

/// What this system says of a recording that is nothing but zeros, or
/// nothing where that is not a sign of anything. On Windows it is what a
/// muted microphone gives, and what a desktop program is said to get when
/// Settings keeps desktop programs from the microphone.
fn silence_hint() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some(facts::MAC_MICROPHONE_HINT)
    } else if cfg!(windows) {
        Some(facts::WINDOWS_MICROPHONE_HINT)
    } else {
        None
    }
}

/// What to say when no microphone could be opened. Today's app says
/// "microphone unavailable"; this gives the system's reason, and on Windows
/// where to look, since a switch in Settings refuses every desktop program.
fn would_not_open(why: &str, on_windows: bool) -> String {
    let mut words = format!("The microphone could not be opened ({why}). Nothing was recorded.");
    if on_windows {
        words.push_str(" If Windows is keeping apps from it: Settings → Privacy & security → Microphone.");
    }
    words
}

/// How long a desktop gets to answer for a grant it already holds before
/// the start says that one is owed. A restore token is honoured in well
/// under a second.
const PERMISSION_NOTICE_AFTER: Duration = Duration::from_secs(5);
const PERMISSION_OWED: (&str, &str) = (
    "Cadent — your desktop's permission is needed",
    "Cadent can't hear its shortcut or type for you until your desktop allows it. Choose \"Ask my desktop\" in Cadent's tray menu, or click here and use the button in Settings.",
);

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

/// At the first start, bring a person's settings, words and history across
/// from today's Cadent (`bring_over::first_start`). Before anything else
/// reads or writes this app's folder, and never on a later start.
fn settings_from_cadent(data_dir: &Path) -> Option<crate::bring_over::Arrival> {
    use crate::bring_over::{first_start, first_start_source, System};
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let from = first_start_source(System::this(), &var);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        .to_string();
    let arrival = first_start(data_dir, from.as_deref(), &stamp)?;
    match &arrival.rolled_back {
        Some(why) => crate::warn!("first start: nothing was brought from Cadent: {why}"),
        None => crate::info!(
            "first start: brought from Cadent: {}; {}",
            arrival.brought.join(", "),
            if arrival.changed.is_empty() {
                "nothing changed on the way".to_string()
            } else {
                arrival.changed.join(" ")
            }
        ),
    }
    Some(arrival)
}

fn run_loop() -> i32 {
    let data_dir = config::data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    crate::log::init(&data_dir.join("cadent-rs.log"));
    if !platform::single_instance() {
        let asked = platform::raise_running();
        crate::info!(
            "Cadent is already running; this copy is leaving{}",
            if asked {
                ", having asked it for its settings"
            } else {
                ""
            }
        );
        return 0;
    }
    platform::keep_full_speed();
    let arrival = settings_from_cadent(&data_dir);
    let (events, inbox) = channel::<Event>();
    watch_signals(events.clone());
    platform::on_asked({
        let events = Mutex::new(events.clone());
        move |asked| {
            let event = match asked {
                platform::Asked::Settings => Event::Show,
                platform::Asked::About => Event::About,
                platform::Asked::Notice => Event::NoticeClicked,
            };
            let _ = events.lock().unwrap().send(event);
        }
    });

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
    let current = Arc::new(CurrentEngine(RwLock::new(Arc::new(WorkerEngine::new(
        spec, idle,
    )))));
    let mut engine: Arc<dyn SpeechEngine> = current.clone();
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
    for chord in [&cfg.hotkey, &cfg.cleanup_hotkey] {
        if let (Tier::Whole, Some(reason)) = (caps.tier, platform::chord_never_fires(chord)) {
            crate::warn!("hotkey: config.json names {chord:?}. {reason}");
        }
    }
    platform.hotkey_tap.watch_also(
        "cleanup",
        "Turn Cadent's cleanup on or off",
        &platform::runnable_cleanup_combo(&cfg.cleanup_hotkey, &caps),
    );
    let hotkeys = match Hotkeys::new(&cfg, &caps) {
        Ok(hotkeys) => Arc::new(hotkeys),
        Err(e) => {
            crate::warn!("hotkey: {e}");
            return 1;
        }
    };
    let heard = hotkeys.clone();
    let epoch = Instant::now();
    let chord_events = Mutex::new(events.clone());
    let chord_keyboard = platform.keyboard.clone();
    let started = platform.hotkey_tap.start(
        &combo,
        Arc::new(move |key, down, injected| {
            let now = Instant::now();
            let events = chord_events.lock().unwrap();
            match heard.on_key(key, down, injected, (now - epoch).as_secs_f64()) {
                Heard::Captured(key, down) => {
                    let _ = events.send(Event::Captured(key, down));
                }
                Heard::Chords {
                    actions,
                    cleanup_tapped,
                } => {
                    for action in actions {
                        if action == Action::MaskMenu {
                            chord_keyboard.send_mask_key();
                        }
                        let _ = events.send(Event::Chord(action, now));
                    }
                    if cleanup_tapped {
                        let _ = events.send(Event::CleanupTap);
                    }
                }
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
    cleanup.set_min_kept(cfg.cleanup_min_kept);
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
    let session = facts::Session {
        tier: caps.tier,
        hotkey_available: caps.hotkey_available,
        paste_available: caps.tier == Tier::Whole || caps.paste.is_some(),
        desktop_name: platform::desktop_name(),
        names_focused_app: caps.tier != Tier::Reduced,
        tray_available: true,
    };
    let from_window = Mutex::new(events.clone());
    let windows = Host::new(Box::new(AsTheSessionIs {
        session,
        executable: uihost::window_executable(),
        data_dir: data_dir.clone(),
        from_window: Arc::new(move |window, message| {
            let _ = from_window.lock().unwrap().send(Event::Window(window, message));
        }),
    }));
    let mut app = App {
        caps: caps.clone(),
        hotkey_tap: platform.hotkey_tap.clone(),
        hotkeys,
        speech: current,
        idle,
        windows,
        setup_owed: false,
        pill_preview: false,
        notice_leads_to: std::cell::RefCell::new(None),
        permission_notice_due: None,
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
        microphone_said_missing: None,
        focused_app: platform.focused_app.clone(),
    };
    crate::info!(
        "data: {} (hotkey {})",
        app.data_dir.display(),
        if app.hotkey_ok { "bound" } else { "unavailable" }
    );
    app.refresh();
    // A chosen microphone that the arrival notice has just said is not
    // connected is not said again at the first dictation.
    if let (Some(arrival), Some(name)) = (&arrival, app.cfg.input_device.clone()) {
        let said = arrival.body();
        if said.contains(name.as_str()) && said.contains("isn't connected") {
            app.microphone_said_missing = Some(name);
        }
    }
    if let Some(arrival) = &arrival {
        let tone = if arrival.rolled_back.is_some() {
            Tone::Warning
        } else {
            Tone::Information
        };
        app.toast(arrival.title(), &arrival.body(), tone);
    }
    if app.needs_setup() {
        app.set_setup_owed(true);
        app.open_window(Window::Wizard, "");
    } else {
        app.lead_to_the_permission();
        if cfg!(target_os = "linux") && app.permission_poll {
            app.permission_notice_due = Some(Instant::now() + PERMISSION_NOTICE_AFTER);
        }
        app.ensure_speech();
        app.reconcile_cleanup();
    }
    app.refresh();

    loop {
        let event = match inbox.recv_timeout(app.next_wake(poll)) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => {
                app.pill_timer();
                app.max_utterance();
                app.say_permission_owed();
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
        app.say_permission_owed();
    }
    crate::info!("quitting");
    app.windows.close_all();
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_recording_of_nothing_but_zeros_is_a_microphone_macos_has_not_allowed() {
        let mac = Some(crate::facts::MAC_MICROPHONE_HINT);
        let hint = super::dead_microphone_hint(&[0.0; 1600], mac).unwrap();
        assert!(hint.contains("Microphone permission for Cadent"));
        assert_eq!(super::dead_microphone_hint(&[0.0, 0.0, 1e-6], mac), None);
        assert_eq!(super::dead_microphone_hint(&[], mac), None);
        assert_eq!(super::dead_microphone_hint(&[0.0; 1600], None), None);
    }

    #[test]
    fn on_windows_silence_names_the_mute_and_the_privacy_switch() {
        let hint =
            super::dead_microphone_hint(&[0.0; 1600], Some(crate::facts::WINDOWS_MICROPHONE_HINT)).unwrap();
        assert!(hint.contains("muted") && hint.contains("Let desktop apps access your microphone"));
        assert!(
            hint.chars().count() <= 255,
            "Windows shows 255 characters of a notification"
        );
        #[cfg(windows)]
        assert_eq!(super::silence_hint(), Some(crate::facts::WINDOWS_MICROPHONE_HINT));
    }

    #[test]
    fn a_microphone_that_would_not_open_is_said_with_the_systems_reason_and_where_to_look() {
        let said = super::would_not_open("Access is denied.", true);
        assert!(
            said.starts_with("The microphone could not be opened (Access is denied.). Nothing was recorded.")
        );
        assert!(said.contains("Privacy & security → Microphone"));
        assert!(!super::would_not_open("no input device", false).contains("Windows"));
    }

    use super::*;
    use crate::keys::{XK_ALT_L, XK_CONTROL_L, XK_F1, XK_SHIFT_L, XK_SUPER_L};
    use crate::platform::capabilities_for;

    fn whole() -> Capabilities {
        capabilities_for(Tier::Whole, true, None)
    }

    fn press(hotkeys: &Hotkeys, keys: &[u32], at: f64) -> Vec<Heard> {
        let mut heard = Vec::new();
        for key in keys {
            heard.push(hotkeys.on_key(*key, true, false, at));
        }
        for key in keys.iter().rev() {
            heard.push(hotkeys.on_key(*key, false, false, at + 1.0));
        }
        heard
    }

    fn actions(heard: &[Heard]) -> Vec<Action> {
        heard
            .iter()
            .flat_map(|h| match h {
                Heard::Chords { actions, .. } => actions.clone(),
                Heard::Captured(..) => Vec::new(),
            })
            .collect()
    }

    fn cleanup_taps(heard: &[Heard]) -> usize {
        heard
            .iter()
            .filter(|h| {
                matches!(
                    h,
                    Heard::Chords {
                        cleanup_tapped: true,
                        ..
                    }
                )
            })
            .count()
    }

    #[test]
    fn a_new_chord_is_listened_for_without_a_restart() {
        let mut cfg = Config {
            hotkey_mode: "hold".into(),
            ..Config::default()
        };
        let hotkeys = Hotkeys::new(&cfg, &whole()).unwrap();
        let old = [XK_CONTROL_L, XK_SUPER_L];
        let new = [XK_CONTROL_L, XK_ALT_L, XK_F1 + 8];
        assert!(actions(&press(&hotkeys, &old, 0.0)).contains(&Action::Start));
        assert!(!actions(&press(&hotkeys, &new, 10.0)).contains(&Action::Start));

        cfg.hotkey = "<ctrl>+<alt>+f9".into();
        hotkeys.rebind(&cfg, &whole()).unwrap();
        assert!(!actions(&press(&hotkeys, &old, 20.0)).contains(&Action::Start));
        let heard = actions(&press(&hotkeys, &new, 30.0));
        assert!(
            heard.contains(&Action::Start) && heard.contains(&Action::Stop),
            "{heard:?}"
        );
    }

    #[test]
    fn the_cleanup_chord_is_replaced_with_the_dictation_chord() {
        let mut cfg = Config::default();
        let hotkeys = Hotkeys::new(&cfg, &whole()).unwrap();
        let old = [XK_CONTROL_L, XK_SHIFT_L, XK_ALT_L];
        let new = [XK_CONTROL_L, XK_ALT_L, XK_F1 + 9];
        assert_eq!(cleanup_taps(&press(&hotkeys, &old, 0.0)), 1);
        cfg.cleanup_hotkey = "<ctrl>+<alt>+f10".into();
        hotkeys.rebind(&cfg, &whole()).unwrap();
        assert_eq!(cleanup_taps(&press(&hotkeys, &old, 10.0)), 0);
        assert_eq!(cleanup_taps(&press(&hotkeys, &new, 20.0)), 1);
    }

    #[test]
    fn a_chord_that_cannot_be_read_leaves_the_one_in_use() {
        let mut cfg = Config {
            hotkey_mode: "hold".into(),
            ..Config::default()
        };
        let hotkeys = Hotkeys::new(&cfg, &whole()).unwrap();
        cfg.hotkey = "<ctrl>+<nonsense>".into();
        assert!(hotkeys.rebind(&cfg, &whole()).is_err());
        assert!(actions(&press(&hotkeys, &[XK_CONTROL_L, XK_SUPER_L], 0.0)).contains(&Action::Start));
    }

    #[test]
    fn while_a_window_records_a_chord_the_keys_are_its_and_nothing_fires() {
        let cfg = Config {
            hotkey_mode: "hold".into(),
            ..Config::default()
        };
        let hotkeys = Hotkeys::new(&cfg, &whole()).unwrap();
        hotkeys.capture(true);
        let heard = press(&hotkeys, &[XK_CONTROL_L, XK_SUPER_L], 0.0);
        assert_eq!(
            heard,
            vec![
                Heard::Captured(XK_CONTROL_L, true),
                Heard::Captured(XK_SUPER_L, true),
                Heard::Captured(XK_SUPER_L, false),
                Heard::Captured(XK_CONTROL_L, false),
            ]
        );
        assert_eq!(
            hotkeys.on_key(XK_CONTROL_L, true, true, 5.0),
            Heard::Chords {
                actions: Vec::new(),
                cleanup_tapped: false
            },
            "a key Cadent sent itself is never handed to a window"
        );
        hotkeys.capture(false);
        hotkeys.rebind(&cfg, &whole()).unwrap();
        assert!(actions(&press(&hotkeys, &[XK_CONTROL_L, XK_SUPER_L], 10.0)).contains(&Action::Start));
    }

    #[test]
    fn a_modifier_only_chord_gives_way_where_the_desktop_needs_a_key() {
        let cfg = Config {
            hotkey_mode: "hold".into(),
            ..Config::default()
        };
        let portal = capabilities_for(Tier::Portal, true, None);
        let hotkeys = Hotkeys::new(&cfg, &portal).unwrap();
        assert!(!actions(&press(&hotkeys, &[XK_CONTROL_L, XK_SUPER_L], 0.0)).contains(&Action::Start));
        assert!(actions(&press(&hotkeys, &[XK_CONTROL_L, XK_SUPER_L, 0x20], 10.0)).contains(&Action::Start));
    }

    #[test]
    fn a_change_restarts_only_what_it_touches() {
        let before = Config::default();
        assert_eq!(changes(&before, &before.clone()), Changes::default());
        let case = |edit: &dyn Fn(&mut Config)| {
            let mut after = before.clone();
            edit(&mut after);
            changes(&before, &after)
        };
        let only = |field: &dyn Fn(&mut Changes)| {
            let mut wanted = Changes::default();
            field(&mut wanted);
            wanted
        };
        assert_eq!(case(&|c| c.hotkey = "f9".into()), only(&|c| c.hotkeys = true));
        assert_eq!(
            case(&|c| c.hotkey_mode = "hold".into()),
            only(&|c| c.hotkeys = true)
        );
        assert_eq!(
            case(&|c| c.cleanup_hotkey = "f10".into()),
            only(&|c| c.hotkeys = true)
        );
        assert_eq!(case(&|c| c.min_hold_ms = 50), only(&|c| c.hotkeys = true));
        assert_eq!(
            case(&|c| c.input_device = Some("Headset".into())),
            only(&|c| c.microphone = true)
        );
        assert_eq!(
            case(&|c| c.stt_model = "parakeet-110m".into()),
            only(&|c| c.speech = true)
        );
        assert_eq!(case(&|c| c.stt_device = "cpu".into()), only(&|c| c.speech = true));
        assert_eq!(
            case(&|c| c.llm_model_path = "other.gguf".into()),
            only(&|c| c.cleanup_model = true)
        );
        assert_eq!(
            case(&|c| c.llm_runtime = "cpu".into()),
            only(&|c| c.cleanup_model = true)
        );
        assert_eq!(
            case(&|c| c.cleanup_mode = true),
            only(&|c| c.cleanup_wanted = true)
        );
        assert_eq!(
            case(&|c| c.paused = true),
            only(&|c| {
                c.paused = true;
                c.cleanup_wanted = true;
            })
        );
        assert_eq!(
            case(&|c| c
                .app_overrides
                .push(config::AppOverride::new("x.exe", "clipboard"))),
            only(&|c| c.overrides = true)
        );
        assert_eq!(case(&|c| c.show_overlay = false), only(&|c| c.overlay = true));
        assert_eq!(case(&|c| c.overlay_anchor_x = 0.25), only(&|c| c.overlay = true));
        assert_eq!(case(&|c| c.theme = "dark".into()), only(&|c| c.theme = true));
        assert_eq!(
            case(&|c| c.history_retention_days = 30),
            only(&|c| c.retention = true)
        );
        assert_eq!(case(&|c| c.autostart = true), only(&|c| c.autostart = true));
        assert_eq!(case(&|c| c.setup_complete = true), Changes::default());
    }

    struct Named(&'static str, Arc<Mutex<Vec<&'static str>>>);

    impl SpeechEngine for Named {
        fn prepare(&self) {}
        fn transcribe(&self, _pcm: &[f32], _vocabulary: &[String]) -> Result<String, String> {
            Ok(self.0.to_string())
        }
        fn landed(&self) -> Option<Landed> {
            None
        }
        fn release(&self) {
            self.1.lock().unwrap().push(self.0);
        }
    }

    #[test]
    fn a_new_speech_engine_takes_over_and_the_old_one_is_released() {
        let released = Arc::new(Mutex::new(Vec::new()));
        let current = CurrentEngine(RwLock::new(Arc::new(Named("first", released.clone()))));
        assert_eq!(current.transcribe(&[], &[]).unwrap(), "first");
        current.replace(Arc::new(Named("second", released.clone())));
        assert_eq!(current.transcribe(&[], &[]).unwrap(), "second");
        assert_eq!(*released.lock().unwrap(), vec!["first"]);
    }
}
