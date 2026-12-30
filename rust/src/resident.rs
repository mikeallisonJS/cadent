//! The resident process: tray, hotkey, microphone, speech and injection, in
//! one loop. Every dictation is hotkey press, capture, release, transcribe,
//! insert; the loop logs how long release-to-text took.

use crate::audio::Recorder;
use crate::chord::{Action, ChordStateMachine, Mode};
use crate::config;
use crate::inject::{InjectionResult, Injector, Outcome};
use crate::platform::{self, PillState, Tier};
use crate::speech::session::{WorkerEngine, IDLE};
use crate::speech::{self, SpeechEngine, SAMPLE_RATE};
use crate::tray::{Command, Mark, Tray};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum Event {
    Chord(Action, Instant),
    Tray(Command),
    SpeechReady,
    Quit,
}

const HEALTH_POLL: Duration = Duration::from_secs(10);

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
/// ends the loop cleanly instead, and with `CADENT_TEST_SIGNALS` set two more
/// stand in for the hotkey; `cadent signal <pid> quit|down|up` raises them.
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
    fn new(cfg: &config::Config) -> Microphone {
        let fake = std::env::var_os("CADENT_FAKE_MIC").and_then(|path| {
            match crate::wav::read(std::path::Path::new(&path)) {
                Ok(clip) => Some(crate::audio::resample(
                    &clip.samples,
                    clip.sample_rate,
                    SAMPLE_RATE,
                )),
                Err(e) => {
                    crate::warn!("CADENT_FAKE_MIC: {e}");
                    None
                }
            }
        });
        Microphone {
            recorder: Recorder::new(cfg.input_device.clone(), cfg.max_utterance_seconds),
            fake,
        }
    }

    fn start(&self) {
        if self.fake.is_none() {
            self.recorder.start();
        }
    }

    fn stop(&self) -> Vec<f32> {
        match &self.fake {
            Some(samples) => samples.clone(),
            None => self.recorder.stop(),
        }
    }
}

fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

pub fn run() -> i32 {
    let data_dir = config::data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    crate::log::init(&data_dir.join("cadent-rs.log"));
    let cfg = config::load(&data_dir.join("config.json"));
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
    let model_present = spec.path.is_file();
    if !model_present {
        crate::warn!(
            "speech: {} is missing; see rust/README.md for where to get it",
            spec.path.display()
        );
    }
    let idle = std::env::var("CADENT_IDLE_UNLOAD_S")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_secs)
        .unwrap_or(IDLE);
    let engine: Arc<dyn SpeechEngine> = Arc::new(WorkerEngine::new(spec, idle));
    if model_present {
        let (engine, ready) = (engine.clone(), events.clone());
        let _ = std::thread::Builder::new()
            .name("cadent-speech-start".into())
            .spawn(move || {
                let _ = engine.transcribe(&[0.0; SAMPLE_RATE as usize], &[]);
                let _ = ready.send(Event::SpeechReady);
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
    let injector = Injector {
        overrides: cfg.app_overrides.clone(),
        default_strategy: match (&cfg.injection_method, caps.tier) {
            (Some(method), Tier::Whole) => method.clone(),
            (Some(method), _) if caps.injection_rungs.contains(&"paste") || method != "clipboard" => {
                method.clone()
            }
            _ => caps.default_strategy.to_string(),
        },
        capabilities: caps.clone(),
        keyboard: platform.keyboard.clone(),
        clipboard: platform.clipboard.clone(),
        focused_app: platform.focused_app.clone(),
        modifier_timeout: Duration::from_secs(2),
    };

    let only_app = std::env::var("CADENT_ONLY_APP").ok();
    let mut paused = cfg.paused;
    let mut recording = false;
    let mut last_view = None;
    let pill = |state: PillState| {
        if let Some(pill) = &platform.pill {
            pill.show(state);
        }
    };
    let mut refresh = |paused: bool, activity: Option<&str>, engine: &Arc<dyn SpeechEngine>| {
        let granted = platform.focused_app.permission_granted();
        let hotkey_ok = started.is_ok() && caps.hotkey_available;
        let (mark, status) = if !model_present {
            (Mark::Attention, "Speech model missing".to_string())
        } else if !hotkey_ok {
            (Mark::Attention, "Hotkey unavailable in this session".to_string())
        } else if !granted {
            (Mark::Attention, "Needs your desktop's permission".to_string())
        } else if paused {
            (Mark::Paused, "Paused".to_string())
        } else if let Some(activity) = activity {
            (Mark::Ready, activity.to_string())
        } else {
            let hotkey = platform.hotkey_tap.binding().unwrap_or_else(|| combo.clone());
            match engine.landed() {
                Some(landed) => (Mark::Ready, format!("Ready ({hotkey}; {})", landed.device)),
                None => (Mark::Ready, format!("Ready ({hotkey}; model unloaded)")),
            }
        };
        let view = (mark, status.clone(), paused, !granted);
        if last_view.as_ref() != Some(&view) {
            last_view = Some(view);
            tray.update(move |v| {
                v.mark = mark;
                v.status = status;
                v.paused = paused;
                v.permission_owed = !granted;
            });
        }
    };
    refresh(paused, Some("Loading the speech model"), &engine);

    let poll = if caps.tier == Tier::Whole {
        Duration::from_secs(3600)
    } else {
        HEALTH_POLL
    };
    loop {
        let event = match inbox.recv_timeout(poll) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => {
                refresh(paused, None, &engine);
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match event {
            Event::Quit | Event::Tray(Command::Quit) => break,
            Event::SpeechReady => refresh(paused, None, &engine),
            Event::Tray(Command::TogglePause) => {
                paused = !paused;
                refresh(paused, None, &engine);
            }
            Event::Tray(Command::AskPermission) => platform.hotkey_tap.request_permission(),
            Event::Chord(Action::MaskMenu, _) => {}
            Event::Chord(Action::Start, _) => {
                if paused || recording || !model_present {
                    continue;
                }
                recording = true;
                microphone.start();
                engine.prepare();
                pill(PillState::Recording);
                refresh(paused, Some("Listening"), &engine);
            }
            Event::Chord(Action::Discard, _) => {
                if recording {
                    recording = false;
                    let _ = microphone.stop();
                    pill(PillState::Hidden);
                    refresh(paused, None, &engine);
                }
            }
            Event::Chord(Action::Stop, released) => {
                if !recording {
                    continue;
                }
                recording = false;
                let audio = microphone.stop();
                let captured = Instant::now();
                pill(PillState::Working);
                let seconds = audio.len() as f64 / SAMPLE_RATE as f64;
                if audio.is_empty() {
                    crate::info!("dictation: nothing captured");
                    pill(PillState::Hidden);
                    refresh(paused, None, &engine);
                    continue;
                }
                let transcript = engine.transcribe(&audio, &[]);
                let transcript = match std::env::var("CADENT_TEST_TEXT") {
                    Ok(replacement) => transcript.map(|_| replacement),
                    Err(_) => transcript,
                };
                let text_at = Instant::now();
                match transcript {
                    Ok(text) if text.is_empty() => {
                        crate::info!(
                            "dictation: audio_s={seconds:.2} level={:.4} outcome=empty",
                            level(&audio)
                        )
                    }
                    Ok(text) => {
                        let app = injector.focused_app_name();
                        let result = match &only_app {
                            Some(only) if !only.eq_ignore_ascii_case(&app) => InjectionResult {
                                outcome: Outcome::NotifyOnly,
                                on_clipboard: false,
                                detail: format!("CADENT_ONLY_APP is {only}"),
                                typing_failed: false,
                            },
                            _ => injector.insert(&text, &app),
                        };
                        crate::info!(
                            "dictation: audio_s={seconds:.2} level={:.4} capture_stop_ms={} engine_ms={} release_to_text_ms={} inject_ms={} outcome={:?} app={app} chars={} detail={:?}",
                            level(&audio),
                            (captured - released).as_millis(),
                            (text_at - captured).as_millis(),
                            (text_at - released).as_millis(),
                            text_at.elapsed().as_millis(),
                            result.outcome,
                            text.chars().count(),
                            result.detail
                        );
                        if std::env::var_os("CADENT_LOG_TEXT").is_some() {
                            crate::info!("dictation: text={text:?}");
                        }
                        if result.outcome == Outcome::Failed {
                            crate::warn!("dictation: {}", result.detail);
                        }
                    }
                    Err(e) => crate::warn!("dictation: audio_s={seconds:.2} speech failed: {e}"),
                }
                pill(PillState::Hidden);
                refresh(paused, None, &engine);
            }
        }
    }
    crate::info!("quitting");
    engine.release();
    0
}
