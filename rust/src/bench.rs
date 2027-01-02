//! `cadent bench`: times the engine through the seam, one row per clip.

use crate::speech::inprocess::InProcessEngine;
use crate::speech::session::WorkerEngine;
use crate::speech::{ModelSpec, Rung, SpeechEngine, SAMPLE_RATE};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

pub fn run(args: &[String]) -> i32 {
    let Some(model) = value(args, "--model") else {
        eprintln!("usage: cadent bench --model FILE --clips A.wav,B.wav [--rung gpu|cpu] [--runs N] [--threads N] [--in-process] [--engine-env NAME=VALUE]");
        return 2;
    };
    if let Some((name, value)) = value(args, "--engine-env").and_then(|pair| pair.split_once('=')) {
        crate::speech::runtime::set_for_engine(name, value);
    }
    let rung = if value(args, "--rung") == Some("cpu") {
        Rung::Cpu
    } else {
        Rung::Gpu
    };
    let runs: usize = value(args, "--runs").and_then(|v| v.parse().ok()).unwrap_or(5);
    let threads = value(args, "--threads")
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(crate::speech::worker_threads);
    let spec = ModelSpec {
        path: PathBuf::from(model),
        cpu_path: None,
        ladder: vec![rung],
        threads,
    };
    let engine: Box<dyn SpeechEngine> = if args.iter().any(|a| a == "--in-process") {
        Box::new(InProcessEngine::new(spec))
    } else {
        Box::new(WorkerEngine::new(spec, Duration::from_secs(3600)))
    };
    let started = Instant::now();
    engine.prepare();
    let first = engine.transcribe(&vec![0.0; SAMPLE_RATE as usize], &[]);
    let ready_ms = started.elapsed().as_millis();
    if let Err(err) = first {
        eprintln!("load failed: {err}");
        return 1;
    }
    let landed = engine.landed();
    println!("model={model} threads={threads} landed={landed:?} ready_ms={ready_ms}");
    for clip in value(args, "--clips")
        .unwrap_or("")
        .split(',')
        .filter(|c| !c.is_empty())
    {
        let audio = match crate::wav::read(std::path::Path::new(clip)) {
            Ok(audio) => crate::audio::resample(&audio.samples, audio.sample_rate, SAMPLE_RATE),
            Err(err) => {
                eprintln!("{err}");
                return 1;
            }
        };
        let mut times = Vec::new();
        let mut text = String::new();
        for _ in 0..runs {
            let lap = Instant::now();
            match engine.transcribe(&audio, &[]) {
                Ok(t) => text = t,
                Err(err) => {
                    eprintln!("run failed: {err}");
                    return 1;
                }
            }
            times.push(lap.elapsed().as_secs_f64());
        }
        let first = times[0];
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "clip={clip} seconds={:.1} first={first:.3} median={:.3} min={:.3} max={:.3} text={text:?}",
            audio.len() as f64 / SAMPLE_RATE as f64,
            times[times.len() / 2],
            times[0],
            times[times.len() - 1]
        );
    }
    if let Some(hold) = value(args, "--hold-s").and_then(|v| v.parse::<u64>().ok()) {
        std::thread::sleep(Duration::from_secs(hold));
    }
    engine.release();
    0
}
