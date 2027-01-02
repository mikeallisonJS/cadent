//! The worker's other end: start it, fall back to the CPU, unload it when idle.
//!
//! A worker lives exactly as long as its model. Unloading ends the process,
//! because closing the model alone does not return a GPU backend's memory
//! (PR #249). A press of the hotkey brings it back.

use super::protocol::{read_frame, write_frame, write_samples, Reply, Request};
use super::{Landed, ModelSpec, Rung, SpeechEngine};
use std::io::{BufReader, BufWriter};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const GONE: &str = "the speech worker is gone";

pub const IDLE: Duration = Duration::from_secs(300);
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
const SHADER_TIMEOUT: Duration = Duration::from_secs(180);
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

/// ggml picks Vulkan shaders by tensor size, so one length builds only what
/// that length needs. The first GPU load of a run pays for all of these.
/// Metal builds its whole library when the backend starts, whatever the
/// length, so macOS proves the device with one.
const SHADER_BUILDING_SECONDS: &[u32] = if cfg!(target_os = "macos") {
    &PROVING_SECONDS
} else {
    &[1, 4, 12, 30]
};
const PROVING_SECONDS: [u32; 1] = [1];

pub const WORKER_NAME: &str = "cadent-speech";

/// The worker sits beside the executable that starts it.
pub fn worker_executable() -> Result<std::path::PathBuf, String> {
    if let Some(path) = std::env::var_os("CADENT_SPEECH_WORKER") {
        return Ok(path.into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.with_file_name(format!("{WORKER_NAME}{}", std::env::consts::EXE_SUFFIX)))
}

/// The worker is a console program. Started detached it gets no console at
/// all: no window, and no console host process kept alive beside it.
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Keep a child that is a console program from getting a console.
pub fn detach(command: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, DETACHED_PROCESS);
    #[cfg(not(windows))]
    let _ = command;
}

#[cfg(unix)]
pub fn kill(pid: u32) {
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
}

#[cfg(windows)]
pub fn kill(pid: u32) {
    crate::platform::win32::terminate_process(pid);
}

struct Worker {
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    hung: Arc<AtomicBool>,
}

/// Whether a worker that is gone went by a fault of its own: it hung and was
/// killed for it, it crashed, or it left with an error. One that was ended
/// from outside (`SIGTERM`, `SIGKILL`, a session closing) proved nothing
/// about the GPU, so the next load starts at the top of the ladder again.
/// Where the OS does not say how a process ended, every death is a fault.
fn died_of_a_fault(status: Option<std::process::ExitStatus>, hung: bool) -> bool {
    #[cfg(unix)]
    if let (Some(status), false) = (status, hung) {
        use std::os::unix::process::ExitStatusExt;
        return match status.signal() {
            Some(signal) => !matches!(
                signal,
                libc::SIGTERM | libc::SIGKILL | libc::SIGINT | libc::SIGHUP
            ),
            None => !status.success(),
        };
    }
    let _ = (status, hung);
    true
}

impl Worker {
    fn spawn() -> Result<Worker, String> {
        let mut command = Command::new(worker_executable()?);
        command
            .arg("--worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        detach(&mut command);
        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start the speech worker: {e}"))?;
        let input = BufWriter::new(child.stdin.take().expect("piped"));
        let output = BufReader::new(child.stdout.take().expect("piped"));
        Ok(Worker {
            child,
            input,
            output,
            hung: Arc::default(),
        })
    }

    /// One request and its reply. A worker that has not answered by `timeout`
    /// is killed, which turns a hang into the same error as a death.
    fn ask(&mut self, request: &Request, pcm: Option<&[f32]>, timeout: Duration) -> Result<Reply, String> {
        let done = Arc::new(AtomicBool::new(false));
        let pid = self.child.id();
        let watchdog = {
            let done = done.clone();
            let hung = self.hung.clone();
            std::thread::spawn(move || {
                let deadline = Instant::now() + timeout;
                while !done.load(Ordering::Relaxed) {
                    if Instant::now() >= deadline {
                        hung.store(true, Ordering::Relaxed);
                        kill(pid);
                        return;
                    }
                    std::thread::park_timeout(Duration::from_millis(200));
                }
            })
        };
        let outcome = (|| {
            write_frame(&mut self.input, request)?;
            if let Some(pcm) = pcm {
                write_samples(&mut self.input, pcm)?;
            }
            read_frame::<Reply>(&mut self.output)
        })();
        done.store(true, Ordering::Relaxed);
        watchdog.thread().unpark();
        let _ = watchdog.join();
        match outcome {
            Ok(Reply::Failed { error }) => Err(error),
            Ok(reply) => Ok(reply),
            Err(err) => Err(format!("{GONE}: {err}")),
        }
    }

    fn end(mut self) {
        let _ = write_frame(&mut self.input, &Request::Unload);
        drop(self.input);
        let deadline = Instant::now() + EXIT_TIMEOUT;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                _ => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct State {
    worker: Option<Worker>,
    landed: Option<Landed>,
    loading: bool,
    busy: bool,
    generation: u64,
    last_used: Option<Instant>,
    shaders_built: bool,
    gpu_failed: bool,
    last_error: Option<String>,
}

struct Inner {
    spec: ModelSpec,
    idle: Duration,
    state: Mutex<State>,
    changed: Condvar,
}

pub struct WorkerEngine {
    inner: Arc<Inner>,
}

impl WorkerEngine {
    pub fn new(spec: ModelSpec, idle: Duration) -> Self {
        WorkerEngine {
            inner: Arc::new(Inner {
                spec,
                idle,
                state: Mutex::default(),
                changed: Condvar::new(),
            }),
        }
    }

    pub fn loaded(&self) -> bool {
        self.inner.state.lock().unwrap().worker.is_some()
    }
}

impl Inner {
    fn start_on(&self, rung: Rung, build_shaders: bool) -> Result<(Worker, Landed), String> {
        let mut worker = Worker::spawn()?;
        let path = self.spec.path_on(rung);
        let load = Request::Load {
            model: path.to_string_lossy().into_owned(),
            rung,
            threads: self.spec.threads,
        };
        let started = Instant::now();
        let attempt = (|| {
            let landed = match worker.ask(&load, None, LOAD_TIMEOUT)? {
                Reply::Loaded { landed, .. } => landed,
                other => return Err(format!("unexpected reply to load: {other:?}")),
            };
            let loaded_ms = started.elapsed().as_millis();
            let seconds: &[u32] = if rung == Rung::Gpu && build_shaders {
                SHADER_BUILDING_SECONDS
            } else {
                &PROVING_SECONDS
            };
            let warm = match worker.ask(
                &Request::WarmUp {
                    seconds: seconds.to_vec(),
                },
                None,
                SHADER_TIMEOUT,
            )? {
                Reply::Warm { ms } => ms,
                other => return Err(format!("unexpected reply to warm-up: {other:?}")),
            };
            crate::info!(
                "speech: {} on {} ({}), load {} ms, warm-up {:?} s took {:?} ms, ready in {} ms",
                path.file_name().unwrap_or_default().to_string_lossy(),
                landed.backend,
                landed.device,
                loaded_ms,
                seconds,
                warm,
                started.elapsed().as_millis()
            );
            Ok(landed)
        })();
        match attempt {
            Ok(landed) => Ok((worker, landed)),
            Err(err) => {
                worker.end();
                Err(err)
            }
        }
    }

    fn start(&self, skip_gpu: bool, build_shaders: bool) -> Result<(Worker, Landed, bool), String> {
        let mut last = String::from("no rung to load on");
        let mut gpu_failed = false;
        for rung in &self.spec.ladder {
            if *rung == Rung::Gpu && skip_gpu {
                continue;
            }
            match self.start_on(*rung, build_shaders) {
                Ok((worker, landed)) => return Ok((worker, landed, gpu_failed)),
                Err(err) => {
                    crate::warn!("speech: {rung:?} did not come up: {err}");
                    gpu_failed |= *rung == Rung::Gpu;
                    last = err;
                }
            }
        }
        Err(last)
    }

    /// Bring a worker up unless one is up or on its way. Blocks while loading.
    fn bring_up(self: &Arc<Self>) {
        let (skip_gpu, build_shaders) = {
            let mut state = self.state.lock().unwrap();
            if state.worker.is_some() || state.loading || state.busy {
                return;
            }
            state.loading = true;
            (state.gpu_failed, !state.shaders_built)
        };
        let outcome = self.start(skip_gpu, build_shaders);
        let mut state = self.state.lock().unwrap();
        state.loading = false;
        match outcome {
            Ok((worker, landed, gpu_failed)) => {
                state.shaders_built |= !landed.backend.eq_ignore_ascii_case("cpu");
                state.gpu_failed |= gpu_failed;
                state.worker = Some(worker);
                state.landed = Some(landed);
                state.last_error = None;
                state.last_used = Some(Instant::now());
                state.generation += 1;
                let generation = state.generation;
                let inner = self.clone();
                std::thread::Builder::new()
                    .name("cadent-speech-idle".into())
                    .spawn(move || inner.unload_when_idle(generation))
                    .ok();
            }
            Err(err) => {
                state.landed = None;
                state.last_error = Some(err);
            }
        }
        self.changed.notify_all();
    }

    fn unload_when_idle(&self, generation: u64) {
        loop {
            let wait = {
                let state = self.state.lock().unwrap();
                if state.generation != generation || state.worker.is_none() && !state.busy {
                    return;
                }
                let idle_for = state.last_used.map(|t| t.elapsed()).unwrap_or_default();
                if !state.busy && idle_for >= self.idle {
                    None
                } else {
                    Some(self.idle.saturating_sub(idle_for).max(Duration::from_millis(50)))
                }
            };
            match wait {
                Some(duration) => std::thread::sleep(duration),
                None => break,
            }
        }
        let worker = {
            let mut state = self.state.lock().unwrap();
            if state.generation != generation || state.busy {
                return;
            }
            state.landed = None;
            state.worker.take()
        };
        if let Some(worker) = worker {
            crate::info!("speech: idle for {:.0} s; unloading", self.idle.as_secs_f64());
            worker.end();
        }
    }

    fn run_once(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        let mut worker = {
            let mut state = self.state.lock().unwrap();
            while state.loading || state.busy {
                state = self.changed.wait(state).unwrap();
            }
            match state.worker.take() {
                Some(worker) => {
                    state.busy = true;
                    worker
                }
                None => {
                    return Err(state
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "no speech worker".into()))
                }
            }
        };
        let request = Request::Run {
            samples: pcm.len(),
            vocabulary: vocabulary.to_vec(),
        };
        let reply = worker.ask(&request, Some(pcm), RUN_TIMEOUT);
        let mut state = self.state.lock().unwrap();
        state.busy = false;
        state.last_used = Some(Instant::now());
        let mut status = worker.child.try_wait().ok().flatten();
        let lost = matches!(&reply, Err(e) if e.starts_with(GONE));
        let deadline = Instant::now() + Duration::from_millis(500);
        while lost && status.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
            status = worker.child.try_wait().ok().flatten();
        }
        let mut leftover = None;
        if status.is_none() && !lost {
            state.worker = Some(worker);
        } else {
            state.landed = None;
            let fault = died_of_a_fault(status, worker.hung.load(Ordering::Relaxed));
            crate::warn!(
                "speech: the worker is gone ({}); {}",
                status.map_or("no exit status".to_string(), |s| s.to_string()),
                if fault {
                    "the GPU is not tried again this session"
                } else {
                    "it was ended from outside"
                }
            );
            state.gpu_failed |= fault;
            leftover = status.is_none().then_some(worker);
        }
        self.changed.notify_all();
        drop(state);
        if let Some(worker) = leftover {
            worker.end();
        }
        match reply {
            Ok(Reply::Text { text, .. }) => Ok(text),
            Ok(other) => Err(format!("unexpected reply to run: {other:?}")),
            Err(err) => Err(err),
        }
    }
}

impl SpeechEngine for WorkerEngine {
    fn prepare(&self) {
        let inner = self.inner.clone();
        std::thread::Builder::new()
            .name("cadent-speech-load".into())
            .spawn(move || inner.bring_up())
            .ok();
    }

    fn transcribe(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        self.inner.bring_up();
        match self.inner.run_once(pcm, vocabulary) {
            Ok(text) => Ok(text),
            Err(err) if self.loaded() => Err(err),
            Err(err) => {
                crate::warn!("speech: the worker failed mid-run ({err}); loading again and retrying");
                self.inner.bring_up();
                self.inner.run_once(pcm, vocabulary)
            }
        }
    }

    fn landed(&self) -> Option<Landed> {
        self.inner.state.lock().unwrap().landed.clone()
    }

    fn release(&self) {
        let worker = {
            let mut state = self.inner.state.lock().unwrap();
            while state.loading || state.busy {
                state = self.inner.changed.wait(state).unwrap();
            }
            state.generation += 1;
            state.landed = None;
            state.worker.take()
        };
        if let Some(worker) = worker {
            worker.end();
        }
    }
}

impl Drop for WorkerEngine {
    fn drop(&mut self) {
        self.release();
    }
}
