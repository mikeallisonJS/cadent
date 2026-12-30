//! The worker process: `cadent-speech --worker`.
//!
//! It answers load, warm up and run on its standard streams, and ends when told
//! to unload or when the other end is gone. Either way the model is closed
//! before the process exits, and exiting is what returns its memory.

use super::protocol::{read_frame, read_samples, write_frame, Reply, Request};
use super::runtime::Runtime;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::time::Instant;

/// The reply stream, moved off descriptor 1 so that nothing the runtime
/// prints to standard output can land in the middle of a frame.
#[cfg(unix)]
fn private_stdout() -> File {
    use std::os::fd::FromRawFd;
    unsafe {
        let private = libc::dup(1);
        libc::dup2(2, 1);
        File::from_raw_fd(private)
    }
}

#[cfg(windows)]
fn private_stdout() -> File {
    use std::os::windows::io::FromRawHandle;
    unsafe {
        let private = libc::dup(1);
        if libc::dup2(2, 1) != 0 {
            let nul = libc::open(c"NUL".as_ptr(), libc::O_WRONLY);
            libc::dup2(nul, 1);
        }
        File::from_raw_handle(libc::get_osfhandle(private) as _)
    }
}

#[cfg(unix)]
fn settle_signals() {
    unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::pthread_sigmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
        libc::signal(libc::SIGINT, libc::SIG_IGN);
    }
}

#[cfg(not(unix))]
fn settle_signals() {}

/// On macOS a process that ends with a Metal model still open aborts inside
/// the engine's own teardown. A worker told to terminate therefore closes
/// its model first: the signal is taken on a thread of its own, which waits
/// for a run in flight, closes the model and only then exits. A worker that
/// is stuck is left by the door that runs no teardown at all.
#[cfg(target_os = "macos")]
fn close_the_model_when_told_to_end(runtime: &Shared) {
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);
    let runtime = runtime.clone();
    unsafe {
        let mut ending: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut ending);
        for signal in [libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut ending, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &ending, std::ptr::null_mut());
        let _ = std::thread::Builder::new()
            .name("cadent-speech-signals".into())
            .spawn(move || {
                let mut signal: libc::c_int = 0;
                if libc::sigwait(&ending, &mut signal) != 0 {
                    return;
                }
                let deadline = Instant::now() + PATIENCE;
                while Instant::now() < deadline {
                    if let Ok(mut runtime) = runtime.try_lock() {
                        runtime.close();
                        std::process::exit(0);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                libc::_exit(1);
            });
    }
}

#[cfg(not(target_os = "macos"))]
fn close_the_model_when_told_to_end(_runtime: &Shared) {}

type Shared = std::sync::Arc<std::sync::Mutex<Runtime>>;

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
    settle_signals();
    crate::platform::keep_full_speed();
    let mut output = BufWriter::new(private_stdout());
    let mut input = BufReader::new(std::io::stdin().lock());
    let runtime = Shared::default();
    close_the_model_when_told_to_end(&runtime);
    loop {
        match read_frame::<Request>(&mut input) {
            Ok(Request::Unload) | Err(_) => break,
            Ok(request) => {
                let reply = answer(&mut runtime.lock().unwrap(), request, &mut input);
                if write_frame(&mut output, &reply).is_err() {
                    break;
                }
            }
        }
    }
    runtime.lock().unwrap().close();
    0
}
