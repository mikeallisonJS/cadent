//! The worker process: this executable started with `--speech-worker`.
//!
//! It answers load, warm up and run on its standard streams, and ends when told
//! to unload or when the other end is gone. Either way the model is closed
//! before the process exits, and exiting is what returns its memory.

use super::protocol::{read_frame, read_samples, write_frame, Reply, Request};
use super::runtime::Runtime;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::os::fd::FromRawFd;
use std::path::Path;
use std::time::Instant;

fn private_stdout() -> File {
    unsafe {
        let private = libc::dup(1);
        libc::dup2(2, 1);
        File::from_raw_fd(private)
    }
}

fn answer(runtime: &mut Runtime, request: Request, input: &mut impl std::io::Read) -> Reply {
    let started = Instant::now();
    let outcome = match request {
        Request::Load { model, rung, threads } => {
            runtime
                .load(Path::new(&model), rung, threads)
                .map(|landed| Reply::Loaded {
                    landed,
                    ms: started.elapsed().as_millis() as u64,
                })
        }
        Request::WarmUp { seconds } => {
            let mut ms = Vec::new();
            let mut result = Ok(());
            for s in seconds {
                let lap = Instant::now();
                result = runtime.warm_up(&[s]);
                if result.is_err() {
                    break;
                }
                ms.push(lap.elapsed().as_millis() as u64);
            }
            result.map(|()| Reply::Warm { ms })
        }
        Request::Run { samples, vocabulary } => match read_samples(input, samples) {
            Ok(pcm) => {
                let lap = Instant::now();
                runtime.run(&pcm, &vocabulary).map(|text| Reply::Text {
                    text,
                    ms: lap.elapsed().as_millis() as u64,
                })
            }
            Err(err) => Err(format!("short read of samples: {err}")),
        },
        Request::Unload => Err("unload is not answered".into()),
    };
    outcome.unwrap_or_else(|error| Reply::Failed { error })
}

pub fn serve() -> i32 {
    unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::pthread_sigmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
        libc::signal(libc::SIGINT, libc::SIG_IGN);
    }
    let mut output = BufWriter::new(private_stdout());
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut runtime = Runtime::default();
    loop {
        match read_frame::<Request>(&mut input) {
            Ok(Request::Unload) | Err(_) => break,
            Ok(request) => {
                let reply = answer(&mut runtime, request, &mut input);
                if write_frame(&mut output, &reply).is_err() {
                    break;
                }
            }
        }
    }
    runtime.close();
    0
}
