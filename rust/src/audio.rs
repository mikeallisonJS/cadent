//! Microphone capture: open on press, close on release, hand back 16 kHz mono.
//!
//! As today's app does it: the system's default input (the ALSA route on
//! Linux, with PipeWire or PulseAudio behind it; WASAPI on Windows; CoreAudio
//! on macOS), and nothing open while no dictation is in progress.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use crate::speech::SAMPLE_RATE;

enum Command {
    Start,
    Stop(Sender<Vec<f32>>),
}

pub struct Recorder {
    commands: Sender<Command>,
}

struct Capture {
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
}

fn pick_device(host: &cpal::Host, wanted: Option<&str>) -> Option<cpal::Device> {
    if let Some(name) = wanted {
        if let Ok(devices) = host.input_devices() {
            for device in devices {
                let matches = device.description().map(|d| d.name() == name).unwrap_or(false);
                if matches {
                    return Some(device);
                }
            }
        }
        crate::warn!("audio: input device {name:?} not found; using the default");
    }
    host.default_input_device()
}

fn open(wanted: Option<&str>, max_samples: usize) -> Result<Capture, String> {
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
        let cap = max_samples * rate as usize / SAMPLE_RATE as usize;
        let on_data = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            let mut buffer = sink.lock().unwrap();
            if buffer.len() < cap {
                buffer.extend(
                    data.chunks(channels)
                        .map(|f| f.iter().sum::<f32>() / channels as f32),
                );
            }
        };
        let on_error = |err| crate::warn!("audio: stream error: {err}");
        match device.build_input_stream(config, on_data, on_error, None) {
            Ok(stream) => {
                stream.play().map_err(|e| e.to_string())?;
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

impl Recorder {
    pub fn new(device: Option<String>, max_seconds: u32) -> Recorder {
        let (commands, inbox) = channel::<Command>();
        let max_samples = max_seconds as usize * SAMPLE_RATE as usize;
        std::thread::Builder::new()
            .name("cadent-audio".into())
            .spawn(move || {
                let mut capture: Option<Capture> = None;
                for command in inbox {
                    match command {
                        Command::Start => {
                            capture = None;
                            match open(device.as_deref(), max_samples) {
                                Ok(opened) => capture = Some(opened),
                                Err(err) => crate::warn!("audio: could not open the microphone: {err}"),
                            }
                        }
                        Command::Stop(reply) => {
                            let samples = match capture.take() {
                                Some(Capture {
                                    _stream,
                                    samples,
                                    rate,
                                }) => {
                                    drop(_stream);
                                    let raw = std::mem::take(&mut *samples.lock().unwrap());
                                    resample(&raw, rate, SAMPLE_RATE)
                                }
                                None => Vec::new(),
                            };
                            let _ = reply.send(samples);
                        }
                    }
                }
            })
            .expect("audio thread");
        Recorder { commands }
    }

    pub fn start(&self) {
        let _ = self.commands.send(Command::Start);
    }

    pub fn stop(&self) -> Vec<f32> {
        let (reply, answer) = channel();
        if self.commands.send(Command::Stop(reply)).is_err() {
            return Vec::new();
        }
        answer.recv().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::resample;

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
