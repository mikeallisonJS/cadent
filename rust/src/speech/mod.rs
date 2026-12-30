//! The speech seam.
//!
//! The resident process sees a [`SpeechEngine`]: prepare, transcribe, release,
//! and where the model landed. Nothing above this module knows which runtime
//! reads the file, which backend names it uses, or whether it runs in this
//! process or a child. [`session::WorkerEngine`] hosts the runtime in a worker
//! process, which is what the resident process uses;
//! [`inprocess::InProcessEngine`] hosts the same runtime in the caller's
//! address space, which is what `cadent-speech bench --in-process` uses.

pub mod inprocess;
pub mod protocol;
pub mod runtime;
pub mod session;
pub mod worker;

use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SAMPLE_RATE: u32 = 16_000;

pub const DEFAULT_MODEL: &str = "parakeet-tdt-0.6b-v2-Q4_K_M.gguf";
pub const FAST_MODEL: &str = "parakeet-tdt_ctc-110m-Q8_0.gguf";
pub const MODELS_SUBDIR: &str = "models/transcribe-cpp";

/// A place a model can execute: the platform's one GPU rung, or the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rung {
    Gpu,
    Cpu,
}

/// Where a model landed, read off the runtime and never inferred.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landed {
    pub backend: String,
    pub device: String,
}

#[derive(Debug, Clone)]
pub struct ModelSpec {
    pub path: PathBuf,
    pub ladder: Vec<Rung>,
    pub threads: u32,
}

pub trait SpeechEngine: Send + Sync {
    /// A dictation has begun: have the model ready by the time it ends.
    fn prepare(&self);
    /// 16 kHz mono samples in, text out.
    fn transcribe(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String>;
    fn landed(&self) -> Option<Landed>;
    /// Give the model's memory back now.
    fn release(&self);
}

pub fn ladder_for(stt_device: &str) -> Vec<Rung> {
    if stt_device == "cpu" {
        vec![Rung::Cpu]
    } else {
        vec![Rung::Gpu, Rung::Cpu]
    }
}

/// The model file a `config.json` asks for. Today's rows name runtimes this
/// engine replaces, so they map onto the two rows that remain.
pub fn model_file_for(cfg: &Config) -> &str {
    if cfg.stt_model.ends_with(".gguf") {
        return &cfg.stt_model;
    }
    if cfg.stt_model.contains("110m") {
        return FAST_MODEL;
    }
    DEFAULT_MODEL
}

pub fn spec_for(cfg: &Config, data_dir: &Path) -> ModelSpec {
    let file = model_file_for(cfg);
    let path = if Path::new(file).is_absolute() {
        PathBuf::from(file)
    } else {
        data_dir.join(MODELS_SUBDIR).join(file)
    };
    ModelSpec {
        path,
        ladder: ladder_for(&cfg.stt_device),
        threads: worker_threads(),
    }
}

/// The performance cores of an Apple chip: its efficiency cores slow a run
/// that waits for every thread.
#[cfg(target_os = "macos")]
fn performance_cores() -> Option<usize> {
    let mut count: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    let read = unsafe {
        libc::sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            &mut count as *mut _ as *mut libc::c_void,
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (read == 0 && count > 0).then_some(count as usize)
}

/// Physical cores, capped at eight: the engine's threads spin while they wait.
pub fn worker_threads() -> u32 {
    #[cfg(target_os = "macos")]
    if let Some(cores) = performance_cores() {
        return cores.clamp(1, 8) as u32;
    }
    let mut cores = std::collections::HashSet::new();
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        let (mut package, mut core) = (None, None);
        for line in text.lines().chain(std::iter::once("")) {
            if line.trim().is_empty() {
                if let (Some(p), Some(c)) = (package.take(), core.take()) {
                    cores.insert((p, c));
                }
                continue;
            }
            let mut halves = line.splitn(2, ':');
            let (key, value) = (
                halves.next().unwrap_or("").trim(),
                halves.next().unwrap_or("").trim(),
            );
            match key {
                "physical id" => package = value.parse::<u32>().ok(),
                "core id" => core = value.parse::<u32>().ok(),
                _ => {}
            }
        }
    }
    let physical = if cores.is_empty() {
        std::thread::available_parallelism()
            .map(|n| n.get() / 2)
            .unwrap_or(2)
    } else {
        cores.len()
    };
    physical.clamp(1, 8) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(engine: &str, model: &str, device: &str) -> Config {
        Config {
            stt_engine: engine.into(),
            stt_model: model.into(),
            stt_device: device.into(),
            ..Config::default()
        }
    }

    #[test]
    fn todays_rows_map_onto_the_two_that_remain() {
        assert_eq!(
            model_file_for(&cfg("parakeet", "parakeet-tdt-0.6b-v2", "auto")),
            DEFAULT_MODEL
        );
        assert_eq!(
            model_file_for(&cfg("faster-whisper", "distil-small.en", "auto")),
            DEFAULT_MODEL
        );
        assert_eq!(
            model_file_for(&cfg("transcribe-cpp", FAST_MODEL, "auto")),
            FAST_MODEL
        );
    }

    #[test]
    fn only_an_explicit_cpu_skips_the_gpu_rung() {
        assert_eq!(ladder_for("cpu"), vec![Rung::Cpu]);
        assert_eq!(ladder_for("auto"), vec![Rung::Gpu, Rung::Cpu]);
        assert_eq!(ladder_for("cuda"), vec![Rung::Gpu, Rung::Cpu]);
    }
}
