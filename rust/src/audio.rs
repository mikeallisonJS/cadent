//! Microphone capture: open on press, close on release, hand back 16 kHz mono.
//!
//! As today's app does it: the system's default input (the ALSA route on
//! Linux, with PipeWire or PulseAudio behind it; WASAPI on Windows; CoreAudio
//! on macOS), and nothing open while no dictation is in progress.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::speech::SAMPLE_RATE;

enum Command {
    Start(u64),
    Stop(Sender<Vec<f32>>),
}

/// How long a release waits for a microphone that has not opened yet. An
/// open that takes longer is one the OS is holding, as macOS does while its
/// permission prompt is up, and the dictation is given up so that the loop
/// can go on taking the tray's commands.
const OPEN_PATIENCE: Duration = Duration::from_millis(1500);

/// Dictations are numbered, so that the thread which opens the microphone
/// and the loop which gives up on it agree about which one they mean.
#[derive(Default)]
struct Progress {
    asked: AtomicU64,
    opened: AtomicU64,
    given_up: AtomicU64,
    /// What opening the microphone ran into for the newest dictation.
    trouble: Mutex<Option<Trouble>>,
}

/// What went wrong with the microphone for a dictation, for whoever has to
/// tell the person. (A chosen microphone that is not there is not trouble of
/// this kind: the default one records, and `microphone_stood_in_for` says.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// No microphone opened, for this reason. Nothing was recorded.
    WouldNotOpen(String),
}

pub struct Recorder {
    commands: Sender<Command>,
    level: Level,
    progress: Arc<Progress>,
}

/// A microphone that is open, until it is asked for what it heard.
trait Tape {
    fn finish(self) -> Vec<f32>;
}

impl Tape for Capture {
    fn finish(self) -> Vec<f32> {
        let Capture {
            _stream,
            samples,
            rate,
        } = self;
        drop(_stream);
        let raw = std::mem::take(&mut *samples.lock().unwrap());
        resample(&raw, rate, SAMPLE_RATE)
    }
}

/// The loudness of the most recent buffer, as RMS, for whoever draws a meter.
#[derive(Clone, Default)]
pub struct Level(Arc<AtomicU32>);

impl Level {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    pub fn set(&self, rms: f32) {
        self.0.store(rms.to_bits(), Ordering::Relaxed);
    }
}

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

struct Capture {
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
}

/// The chosen microphone that the last recording could not find, so that it
/// was made with the default one: unplugged, or a headset left at home.
static STOOD_IN_FOR: Mutex<Option<String>> = Mutex::new(None);

/// The chosen microphone the last recording had to do without, if it did.
pub fn microphone_stood_in_for() -> Option<String> {
    STOOD_IN_FOR.lock().unwrap().clone()
}

fn pick_device(host: &cpal::Host, wanted: Option<&str>) -> Option<cpal::Device> {
    let mut stood_in_for = None;
    if let Some(name) = wanted {
        if let Ok(devices) = host.input_devices() {
            for device in devices {
                let matches = device.description().map(|d| d.name() == name).unwrap_or(false);
                if matches {
                    *STOOD_IN_FOR.lock().unwrap() = None;
                    return Some(device);
                }
            }
        }
        crate::warn!("audio: input device {name:?} not found; using the default");
        stood_in_for = Some(name.to_string());
    }
    *STOOD_IN_FOR.lock().unwrap() = stood_in_for;
    host.default_input_device()
}

fn open(wanted: Option<&str>, max_samples: usize, level: &Level) -> Result<Capture, String> {
    let host = cpal::default_host();
    let device = pick_device(&host, wanted).ok_or("no input device")?;
    let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(SAMPLE_RATE as usize * 8)));
    let mono_16k = cpal::StreamConfig {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        buffer_size: cpal::BufferSize::Default,
    };
    let fallback = device.default_input_config().map(|c| c.config()).ok();
    let mut last = String::from("no usable input configuration");
    for config in std::iter::once(mono_16k).chain(fallback) {
        let channels = config.channels.max(1) as usize;
        let rate = config.sample_rate;
        let sink = samples.clone();
        let heard = level.clone();
        let cap = max_samples * rate as usize / SAMPLE_RATE as usize;
        let on_data = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            if cap == 0 {
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|f| f.iter().sum::<f32>() / channels as f32)
                    .collect();
                heard.set(rms(&mono));
                return;
            }
            let mut buffer = sink.lock().unwrap();
            if buffer.len() < cap {
                let from = buffer.len();
                buffer.extend(
                    data.chunks(channels)
                        .map(|f| f.iter().sum::<f32>() / channels as f32),
                );
                heard.set(rms(&buffer[from..]));
            }
        };
        let on_error = |err| crate::warn!("audio: stream error: {err}");
        match device.build_input_stream(config, on_data, on_error, None) {
            Ok(stream) => {
                stream.play().map_err(|e| e.to_string())?;
                let name = device
                    .description()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default();
                crate::info!("audio: recording from {name:?} at {rate} Hz");
                return Ok(Capture {
                    _stream: stream,
                    samples,
                    rate,
                });
            }
            Err(err) => last = err.to_string(),
        }
    }
    Err(last)
}

/// The default microphone and the format it offers, read without opening it.
pub fn default_input() -> Option<String> {
    let device = cpal::default_host().default_input_device()?;
    let name = device.description().map(|d| d.name().to_string()).ok()?;
    let format = device
        .default_input_config()
        .map(|c| format!("{} Hz, {} ch", c.sample_rate(), c.channels()))
        .unwrap_or_else(|e| e.to_string());
    Some(format!("{name:?} ({format})"))
}

/// Box-filtered linear resampling: enough for speech going down to 16 kHz.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let step = from as f64 / to as f64;
    let width = step.max(1.0);
    let count = (input.len() as f64 / step) as usize;
    (0..count)
        .map(|i| {
            let start = i as f64 * step;
            let (lo, hi) = (start as usize, ((start + width) as usize).min(input.len()));
            let span = &input[lo..hi.max(lo + 1).min(input.len())];
            span.iter().sum::<f32>() / span.len() as f32
        })
        .collect()
}

/// The name of every input device, in name order, each once.
pub fn input_devices() -> Vec<String> {
    let mut names: Vec<String> = cpal::default_host()
        .input_devices()
        .map(|devices| {
            devices
                .filter_map(|device| device.description().map(|d| d.name().to_string()).ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    names
}

impl Recorder {
    /// A microphone that is listened to and never kept: `start` opens it,
    /// the level follows it, and `stop` hands back nothing. It is what a
    /// settings page holds open to answer "is this the right microphone?".
    pub fn monitor(device: Option<String>) -> Recorder {
        Recorder::new(device, 0)
    }

    pub fn new(device: Option<String>, max_seconds: u32) -> Recorder {
        let max_samples = max_seconds as usize * SAMPLE_RATE as usize;
        Recorder::over(move |level| open(device.as_deref(), max_samples, level))
    }

    /// A recorder over anything that opens a microphone.
    fn over<T: Tape + 'static>(open: impl Fn(&Level) -> Result<T, String> + Send + 'static) -> Recorder {
        let (commands, inbox) = channel::<Command>();
        let level = Level::default();
        let heard = level.clone();
        let progress = Arc::new(Progress::default());
        let seen = progress.clone();
        std::thread::Builder::new()
            .name("cadent-audio".into())
            .spawn(move || {
                let mut capture: Option<T> = None;
                for command in inbox {
                    match command {
                        Command::Start(dictation) => {
                            capture = None;
                            heard.set(0.0);
                            if seen.given_up.load(Ordering::SeqCst) >= dictation {
                                continue;
                            }
                            *seen.trouble.lock().unwrap() = match open(&heard) {
                                Ok(opened) => {
                                    capture = Some(opened);
                                    None
                                }
                                Err(err) => {
                                    crate::warn!("audio: could not open the microphone: {err}");
                                    Some(Trouble::WouldNotOpen(err))
                                }
                            };
                            seen.opened.store(dictation, Ordering::SeqCst);
                            if seen.given_up.load(Ordering::SeqCst) >= dictation {
                                capture = None;
                            }
                        }
                        Command::Stop(reply) => {
                            let samples = capture.take().map(Tape::finish).unwrap_or_default();
                            heard.set(0.0);
                            let _ = reply.send(samples);
                        }
                    }
                }
            })
            .expect("audio thread");
        Recorder {
            commands,
            level,
            progress,
        }
    }

    pub fn level(&self) -> Level {
        self.level.clone()
    }

    /// What opening the microphone ran into for the dictation just stopped,
    /// if anything. Read it after `stop`.
    pub fn trouble(&self) -> Option<Trouble> {
        self.progress.trouble.lock().unwrap().clone()
    }

    pub fn start(&self) {
        let dictation = self.progress.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.commands.send(Command::Start(dictation));
    }

    /// What was heard. Empty when the microphone never opened, and empty
    /// without waiting any longer when it is still being opened after
    /// `OPEN_PATIENCE`: whatever it hears once it does open is thrown away.
    pub fn stop(&self) -> Vec<f32> {
        let dictation = self.progress.asked.load(Ordering::SeqCst);
        let (reply, answer) = channel();
        if self.commands.send(Command::Stop(reply)).is_err() {
            return Vec::new();
        }
        let deadline = Instant::now() + OPEN_PATIENCE;
        loop {
            if self.progress.opened.load(Ordering::SeqCst) >= dictation {
                return answer.recv().unwrap_or_default();
            }
            match answer.recv_timeout(Duration::from_millis(20)) {
                Ok(samples) => return samples,
                Err(RecvTimeoutError::Disconnected) => return Vec::new(),
                Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
                Err(RecvTimeoutError::Timeout) => {
                    self.progress.given_up.store(dictation, Ordering::SeqCst);
                    *self.progress.trouble.lock().unwrap() = Some(Trouble::WouldNotOpen(format!(
                        "it had not answered after {} ms",
                        OPEN_PATIENCE.as_millis()
                    )));
                    crate::warn!(
                        "audio: the microphone has not opened after {} ms; this dictation is given up. The system may be waiting for permission.",
                        OPEN_PATIENCE.as_millis()
                    );
                    return Vec::new();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Trouble;
    use super::{resample, rms, Level, Recorder, Tape, OPEN_PATIENCE};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    struct Heard(Vec<f32>);

    impl Tape for Heard {
        fn finish(self) -> Vec<f32> {
            self.0
        }
    }

    #[test]
    fn what_opening_ran_into_is_kept_for_the_dictation_and_cleared_by_the_next() {
        let calls = Arc::new(AtomicU32::new(0));
        let counted = calls.clone();
        let recorder = Recorder::over(move |_| match counted.fetch_add(1, Ordering::SeqCst) {
            0 => Err::<Heard, String>("Access is denied.".into()),
            _ => Ok(Heard(vec![0.5; 4])),
        });
        assert_eq!(recorder.trouble(), None);
        recorder.start();
        assert!(recorder.stop().is_empty());
        assert_eq!(
            recorder.trouble(),
            Some(Trouble::WouldNotOpen("Access is denied.".into()))
        );
        recorder.start();
        assert_eq!(recorder.stop(), vec![0.5; 4]);
        assert_eq!(recorder.trouble(), None);
    }

    #[test]
    fn a_release_gets_what_an_open_microphone_heard() {
        let recorder = Recorder::over(|_| Ok(Heard(vec![0.5; 4])));
        recorder.start();
        assert_eq!(recorder.stop(), vec![0.5; 4]);
        assert!(recorder.stop().is_empty(), "nothing is open after a stop");
    }

    #[test]
    fn a_microphone_that_will_not_open_does_not_hold_the_loop() {
        let opens = Arc::new(AtomicU32::new(0));
        let counted = opens.clone();
        let recorder = Recorder::over(move |_| {
            let slow = counted.fetch_add(1, Ordering::SeqCst) == 0;
            if slow {
                std::thread::sleep(OPEN_PATIENCE * 3);
            }
            Ok(Heard(vec![0.25; 2]))
        });
        recorder.start();
        let released = Instant::now();
        assert!(recorder.stop().is_empty());
        let waited = released.elapsed();
        assert!(waited >= OPEN_PATIENCE && waited < OPEN_PATIENCE + Duration::from_millis(600));
        recorder.start();
        assert!(
            recorder.stop().is_empty(),
            "a press made while the first open hangs is given up too"
        );
        std::thread::sleep(OPEN_PATIENCE * 2);
        recorder.start();
        assert_eq!(
            recorder.stop(),
            vec![0.25; 2],
            "once the device answers, dictation works again"
        );
        assert_eq!(
            opens.load(Ordering::SeqCst),
            2,
            "the press that was given up never opened it"
        );
    }

    #[test]
    fn the_level_is_the_rms_of_what_was_last_heard() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5, -0.5, 0.5, -0.5]) - 0.5).abs() < 1e-6);
        let level = Level::default();
        assert_eq!(level.get(), 0.0);
        let shared = level.clone();
        shared.set(0.25);
        assert_eq!(level.get(), 0.25);
    }

    #[test]
    fn resampling_keeps_the_duration() {
        let one_second = vec![0.25f32; 48_000];
        let out = resample(&one_second, 48_000, 16_000);
        assert_eq!(out.len(), 16_000);
        assert!(out.iter().all(|s| (s - 0.25).abs() < 1e-6));
        assert_eq!(resample(&one_second, 16_000, 16_000).len(), 48_000);
        assert_eq!(resample(&vec![0.0; 44_100], 44_100, 16_000).len(), 16_000);
    }
}
