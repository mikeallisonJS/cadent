//! The cleanup worker: llama.cpp's own `llama-server`, started as a child
//! and spoken to over HTTP on the loopback interface.
//!
//! `docs/research/native-host-language.md` §6 gives three routes to cleanup
//! without `llama-cpp-python`. This is the second. Nothing of llama.cpp is
//! built or linked here, so the speech engine's copy of ggml never meets
//! another, on any OS, and the binary is the one llama.cpp publishes for each
//! OS and backend.
//!
//! The child lives exactly as long as the model does. Cleanup switched on
//! starts it; cleanup switched off, a pause or a quit ends it, and ending it
//! is what gives the model's memory back. It listens on a port of its own
//! choosing on 127.0.0.1 only, and answers nobody who does not hold the key
//! made for this run.

use crate::cleanup::{self, Cleaner, Generator};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SERVER_NAME: &str = "llama-server";
const LOAD_TIMEOUT: Duration = Duration::from_secs(120);
const WARMUP_TIMEOUT: Duration = Duration::from_secs(60);
const EVERY_LAYER: &str = "999";

/// Where a model can run. The names are today's: the accelerator's API is
/// never part of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    Gpu,
    Cpu,
}

impl Landing {
    pub fn as_str(self) -> &'static str {
        match self {
            Landing::Gpu => "gpu",
            Landing::Cpu => "cpu",
        }
    }
}

/// `auto` tries the GPU and then the processor; `cpu` never asks about the
/// GPU; anything else in a hand-edited file is `auto`.
pub fn ladder_for(runtime: &str) -> &'static [Landing] {
    if runtime == "cpu" {
        &[Landing::Cpu]
    } else {
        &[Landing::Gpu, Landing::Cpu]
    }
}

/// What `config.json` asks cleanup to hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadRequest {
    pub model: PathBuf,
    pub runtime: String,
    pub max_tokens: u32,
    pub threads: u32,
}

/// `llama-server` sits in a folder of its own beside the executable, or
/// where `CADENT_LLAMA_SERVER` says.
pub fn server_executable() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("CADENT_LLAMA_SERVER") {
        return Ok(path.into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = format!("{SERVER_NAME}{}", std::env::consts::EXE_SUFFIX);
    Ok(exe.with_file_name(SERVER_NAME).join(name))
}

/// The arguments a rung is started with.
pub fn server_arguments(request: &LoadRequest, landing: Landing, port: u16, key: &str) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "--model",
        &request.model.to_string_lossy(),
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--api-key",
        key,
        "--ctx-size",
        &cleanup::CONTEXT_TOKENS.to_string(),
        "--threads",
        &request.threads.to_string(),
        "--parallel",
        "1",
        "--jinja",
        "--reasoning-format",
        "none",
        "--no-webui",
        "--no-slots",
        "--offline",
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    match landing {
        Landing::Gpu => arguments.extend(["--gpu-layers".to_string(), EVERY_LAYER.to_string()]),
        // On the CPU the engine would otherwise rewrite the weights into a
        // layout of its own, in memory of its own: a second copy of the
        // model beside the mapped file. On beast that is 2,364 MiB private
        // against 681, for no speed that could be measured.
        Landing::Cpu => {
            arguments.extend(["--gpu-layers", "0", "--device", "none", "--no-repack"].map(String::from))
        }
    }
    arguments
}

/// The devices `llama-server --list-devices` names: a header line, then one
/// indented line for each.
pub fn listed_devices(output: &str) -> Vec<String> {
    output
        .lines()
        .skip_while(|line| !line.starts_with("Available devices"))
        .skip(1)
        .filter(|line| line.starts_with(' ') && line.contains(':'))
        .map(|line| line.trim().to_string())
        .collect()
}

/// Whether the server has a GPU to offer. Asked before the GPU rung is
/// tried, because a server told to use a GPU it does not have runs on the
/// processor and says nothing.
fn gpu_offered(executable: &Path) -> bool {
    let mut command = Command::new(executable);
    command.arg("--list-devices").stdin(Stdio::null());
    crate::speech::session::detach(&mut command);
    command
        .output()
        .map(|out| {
            let said = [out.stdout, out.stderr].concat();
            !listed_devices(&String::from_utf8_lossy(&said)).is_empty()
        })
        .unwrap_or(false)
}

/// A key nobody else on the machine can guess, from the kernel's own source
/// of randomness by way of the hasher's seed.
fn fresh_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|_| {
            format!(
                "{:016x}",
                std::collections::hash_map::RandomState::new()
                    .build_hasher()
                    .finish()
            )
        })
        .collect()
}

fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.local_addr().map(|a| a.port()).map_err(|e| e.to_string())
}

/// The body of an HTTP response, whichever way its length was given.
fn body_of(response: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("the response has no end to its headers")?;
    let head = String::from_utf8_lossy(&response[..split]).to_lowercase();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or("the response has no status")?;
    let rest = &response[split + 4..];
    if !head.contains("transfer-encoding: chunked") {
        return Ok((status, rest.to_vec()));
    }
    let mut body = Vec::new();
    let mut at = 0;
    while let Some(line_end) = rest[at..].windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&rest[at..at + line_end]).trim(), 16)
            .map_err(|_| "a chunk has no size")?;
        let start = at + line_end + 2;
        if size == 0 || start + size > rest.len() {
            break;
        }
        body.extend_from_slice(&rest[start..start + size]);
        at = start + size + 2;
    }
    Ok((status, body))
}

/// One request and its whole response, or an error once `deadline` passes.
/// Hanging up is how a generation is abandoned: the server stops when its
/// client is gone.
fn exchange(port: u16, request: &[u8], deadline: Duration) -> Result<(u16, Vec<u8>), String> {
    let until = Instant::now() + deadline;
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, deadline.min(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    stream.write_all(request).map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("the deadline passed".into());
        }
        stream.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => response.extend_from_slice(&buffer[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err("the deadline passed".into())
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    body_of(&response)
}

fn get(port: u16, path: &str, deadline: Duration) -> Result<(u16, Vec<u8>), String> {
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    exchange(port, request.as_bytes(), deadline)
}

/// The request a cleanup is: one system message, one user message, no
/// sampling, a bounded answer.
pub fn chat_request(key: &str, system: &str, user: &str, max_tokens: u32) -> Vec<u8> {
    let body = json!({
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "max_tokens": max_tokens,
        "temperature": 0,
        "stream": false,
        "cache_prompt": true,
    })
    .to_string();
    format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// The text of a chat completion, or the server's own words for why not.
pub fn chat_answer(status: u16, body: &[u8]) -> Result<String, String> {
    let parsed: Value = serde_json::from_slice(body).map_err(|e| format!("the answer is not JSON: {e}"))?;
    if status != 200 {
        let message = parsed["error"]["message"].as_str().unwrap_or("no reason given");
        return Err(format!("the cleanup server answered {status}: {message}"));
    }
    parsed["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "the answer has no text".into())
}

/// A running `llama-server` holding one model.
struct Server {
    child: Child,
    port: u16,
    key: String,
    landing: Landing,
    /// Whatever the platform holds to end the child when this process ends.
    _leash: Option<Box<dyn std::any::Any + Send>>,
}

impl Server {
    /// Start a rung and wait until its model answers. A rung proves itself
    /// by generating a token, because a GPU that loads a model can still be
    /// one that cannot compute with it.
    fn start(
        request: &LoadRequest,
        landing: Landing,
        log: &Path,
        wanted: &AtomicBool,
    ) -> Result<Server, String> {
        if !request.model.is_file() {
            return Err(format!("cleanup model not found: {}", request.model.display()));
        }
        let executable = server_executable()?;
        if !executable.is_file() {
            return Err(format!(
                "cleanup needs {SERVER_NAME} at {}; see rust/README.md",
                executable.display()
            ));
        }
        let (port, key) = (free_port()?, fresh_key());
        let output = std::fs::File::create(log).map_err(|e| e.to_string())?;
        let errors = output.try_clone().map_err(|e| e.to_string())?;
        let mut command = Command::new(&executable);
        command
            .args(server_arguments(request, landing, port, &key))
            .stdin(Stdio::null())
            .stdout(output)
            .stderr(errors);
        crate::speech::session::detach(&mut command);
        let child = command
            .spawn()
            .map_err(|e| format!("could not start {SERVER_NAME}: {e}"))?;
        let leash = crate::platform::adopt_child(&child);
        let mut server = Server {
            child,
            port,
            key,
            landing,
            _leash: leash,
        };
        match server.come_up(wanted, log) {
            Ok(()) => Ok(server),
            Err(e) => {
                server.end();
                Err(e)
            }
        }
    }

    fn come_up(&mut self, wanted: &AtomicBool, log: &Path) -> Result<(), String> {
        let deadline = Instant::now() + LOAD_TIMEOUT;
        loop {
            if !wanted.load(Ordering::Relaxed) {
                return Err("cleanup was switched off while its model was loading".into());
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(format!(
                    "{SERVER_NAME} ended while loading ({status}); see {}",
                    log.display()
                ));
            }
            if matches!(get(self.port, "/health", Duration::from_secs(2)), Ok((200, _))) {
                break;
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "{SERVER_NAME} did not come up in {} s",
                    LOAD_TIMEOUT.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.generate(
            cleanup::SYSTEM_PROMPT,
            &cleanup::user_message(cleanup::WARMUP_TRANSCRIPT),
            cleanup::WARMUP_MAX_TOKENS,
            WARMUP_TIMEOUT,
        )
        .map(drop)
    }

    fn generate(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        deadline: Duration,
    ) -> Result<String, String> {
        let request = chat_request(&self.key, system, user, max_tokens);
        let (status, body) = exchange(self.port, &request, deadline)?;
        chat_answer(status, &body)
    }

    /// End the child. It holds nothing that needs saving, so it is stopped
    /// outright; that is also the one way out that runs none of the engine's
    /// teardown, which is the safe way on a Mac.
    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.end();
    }
}

/// What the lifecycle tells whoever shows it to the user.
pub trait Listener: Send + Sync {
    fn ready(&self, landing: Landing, load: Duration);
    fn failed(&self, detail: &str);
}

struct State {
    request: LoadRequest,
    server: Option<(Server, LoadRequest)>,
    no_think: bool,
    /// `cleanup_min_kept`: the guard's floor, which changes without a reload.
    min_kept: f64,
}

/// Cleanup as the resident process holds it: a wanted flag, a model that is
/// resident only while the flag is up, and `clean`, which returns the raw
/// text whenever anything at all is in the way.
pub struct CleanupSession {
    wanted: Arc<AtomicBool>,
    state: Arc<Mutex<State>>,
    reconciling: Arc<Mutex<()>>,
    busy: AtomicBool,
    listener: Arc<dyn Listener>,
    log: PathBuf,
}

impl CleanupSession {
    pub fn new(request: LoadRequest, listener: Arc<dyn Listener>, log: PathBuf) -> CleanupSession {
        let no_think = crate::models::known(&request.model).is_some_and(|m| m.no_think);
        CleanupSession {
            wanted: Arc::new(AtomicBool::new(false)),
            state: Arc::new(Mutex::new(State {
                request,
                server: None,
                no_think,
                min_kept: cleanup::DEFAULT_MIN_KEPT,
            })),
            reconciling: Arc::new(Mutex::new(())),
            busy: AtomicBool::new(false),
            listener,
            log,
        }
    }

    /// Ask for another model, runtime or length. Nothing loads here; the
    /// next `set_wanted` ends what no longer matches and loads what does.
    pub fn set_request(&self, request: LoadRequest) {
        let mut state = self.state.lock().unwrap();
        state.no_think = crate::models::known(&request.model).is_some_and(|m| m.no_think);
        state.request = request;
    }

    /// Change how much of what was said a cleanup must keep. It applies to
    /// the next cleanup; no model is reloaded for it.
    pub fn set_min_kept(&self, min_kept: f64) {
        self.state.lock().unwrap().min_kept = min_kept;
    }

    /// Where the model is, when one is resident and it is the one asked for.
    pub fn landed(&self) -> Option<Landing> {
        let state = self.state.lock().unwrap();
        state
            .server
            .as_ref()
            .filter(|(_, loaded_for)| *loaded_for == state.request)
            .map(|(server, _)| server.landing)
    }

    pub fn resident(&self) -> bool {
        self.state.lock().unwrap().server.is_some()
    }

    pub fn worker_pid(&self) -> Option<u32> {
        self.state
            .lock()
            .unwrap()
            .server
            .as_ref()
            .map(|(s, _)| s.child.id())
    }

    /// Say whether cleanup is wanted. Cheap, and safe from any thread: the
    /// loading and the ending happen on a thread of their own, one at a time,
    /// and each looks at the flag again when it is done. So a toggle-off that
    /// lands mid-load still ends with nothing resident.
    pub fn set_wanted(self: &Arc<Self>, on: bool) {
        self.wanted.store(on, Ordering::Relaxed);
        let session = self.clone();
        let _ = std::thread::Builder::new()
            .name("cadent-cleanup".into())
            .spawn(move || session.reconcile());
    }

    fn reconcile(&self) {
        let _one_at_a_time = self.reconciling.lock().unwrap();
        loop {
            let wanted = self.wanted.load(Ordering::Relaxed);
            let request = {
                let mut state = self.state.lock().unwrap();
                let current = state
                    .server
                    .as_ref()
                    .is_some_and(|(_, loaded)| *loaded == state.request);
                if wanted && current || !wanted && state.server.is_none() {
                    return;
                }
                if state.server.is_some() {
                    let ended = state.server.take();
                    drop(state);
                    drop(ended);
                    continue;
                }
                state.request.clone()
            };
            let started = Instant::now();
            match self.load(&request) {
                Ok(server) => {
                    let landing = server.landing;
                    self.state.lock().unwrap().server = Some((server, request));
                    if self.wanted.load(Ordering::Relaxed) {
                        self.listener.ready(landing, started.elapsed());
                    }
                }
                Err(_) if !self.wanted.load(Ordering::Relaxed) => {}
                Err(detail) => {
                    self.wanted.store(false, Ordering::Relaxed);
                    self.listener.failed(&detail);
                    return;
                }
            }
        }
    }

    fn load(&self, request: &LoadRequest) -> Result<Server, String> {
        let mut last = String::from("no runtime to load on");
        for landing in ladder_for(&request.runtime) {
            if *landing == Landing::Gpu && !server_executable().is_ok_and(|exe| gpu_offered(&exe)) {
                crate::info!("cleanup: no GPU on offer; skipping it");
                continue;
            }
            match Server::start(request, *landing, &self.log, &self.wanted) {
                Ok(server) => {
                    crate::info!("cleanup: model loaded on {}", landing.as_str());
                    return Ok(server);
                }
                Err(e) => {
                    if !self.wanted.load(Ordering::Relaxed) {
                        return Err(e);
                    }
                    crate::warn!("cleanup: unusable on {}: {e}", landing.as_str());
                    last = e;
                }
            }
        }
        Err(format!("cleanup model could not load on any runtime: {last}"))
    }

    /// A worker that has ended by itself is no longer a model in memory. Say
    /// so, once, so that the tray stops calling cleanup on.
    fn notice_a_dead_worker(&self) {
        let ended = {
            let mut state = self.state.lock().unwrap();
            let gone = state
                .server
                .as_mut()
                .is_some_and(|(server, _)| !matches!(server.child.try_wait(), Ok(None)));
            if gone {
                state.server.take()
            } else {
                None
            }
        };
        if ended.is_some() {
            self.wanted.store(false, Ordering::Relaxed);
            self.listener.failed("the cleanup worker ended unexpectedly.");
        }
    }

    /// End the model now and wait until it is gone. For quitting.
    pub fn release(&self) {
        self.wanted.store(false, Ordering::Relaxed);
        let _one_at_a_time = self.reconciling.lock().unwrap();
        let ended = self.state.lock().unwrap().server.take();
        drop(ended);
    }
}

impl Generator for CleanupSession {
    fn generate(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        deadline: Duration,
    ) -> Result<String, String> {
        let (port, key) = {
            let mut state = self.state.lock().unwrap();
            let request = state.request.clone();
            match &mut state.server {
                Some((server, loaded_for)) if *loaded_for == request => {
                    if !matches!(server.child.try_wait(), Ok(None)) {
                        return Err("the cleanup worker has ended".into());
                    }
                    (server.port, server.key.clone())
                }
                _ => return Err("no cleanup model is resident".into()),
            }
        };
        let request = chat_request(&key, system, user, max_tokens);
        let (status, body) = exchange(port, &request, deadline)?;
        chat_answer(status, &body)
    }
}

impl Cleaner for CleanupSession {
    /// Cleaned text, or `raw` on any failure: no model resident, a
    /// generation already running, the deadline, a crash, or an answer the
    /// guard does not believe.
    fn clean(&self, raw: &str) -> String {
        if self.landed().is_none() || self.busy.swap(true, Ordering::Acquire) {
            return raw.to_string();
        }
        let (no_think, max_tokens, min_kept) = {
            let state = self.state.lock().unwrap();
            (state.no_think, state.request.max_tokens, state.min_kept)
        };
        let cleaned = cleanup::clean_with(self, raw, no_think, max_tokens, min_kept);
        self.busy.store(false, Ordering::Release);
        self.notice_a_dead_worker();
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(runtime: &str) -> LoadRequest {
        LoadRequest {
            model: PathBuf::from("models/llm/Qwen3-4B-Instruct-2507-Q4_K_M.gguf"),
            runtime: runtime.into(),
            max_tokens: 1024,
            threads: 8,
        }
    }

    #[test]
    fn the_ladder_names_no_accelerator_and_cpu_never_asks_about_the_gpu() {
        assert_eq!(ladder_for("auto"), [Landing::Gpu, Landing::Cpu]);
        assert_eq!(ladder_for("cpu"), [Landing::Cpu]);
        assert_eq!(ladder_for("vulkan"), [Landing::Gpu, Landing::Cpu]);
        assert_eq!((Landing::Gpu.as_str(), Landing::Cpu.as_str()), ("gpu", "cpu"));
    }

    #[test]
    fn a_rung_is_started_on_loopback_with_a_key_and_todays_context() {
        let gpu = server_arguments(&request("auto"), Landing::Gpu, 4321, "secret");
        let pairs: Vec<(&str, &str)> = gpu.windows(2).map(|w| (w[0].as_str(), w[1].as_str())).collect();
        for expected in [
            ("--host", "127.0.0.1"),
            ("--port", "4321"),
            ("--api-key", "secret"),
            ("--ctx-size", "4096"),
            ("--threads", "8"),
            ("--parallel", "1"),
            ("--gpu-layers", "999"),
        ] {
            assert!(pairs.contains(&expected), "{expected:?}");
        }
        assert!(gpu.contains(&"--offline".to_string()) && gpu.contains(&"--no-webui".to_string()));
        let cpu = server_arguments(&request("cpu"), Landing::Cpu, 1, "k");
        let pairs: Vec<(&str, &str)> = cpu.windows(2).map(|w| (w[0].as_str(), w[1].as_str())).collect();
        assert!(pairs.contains(&("--gpu-layers", "0")) && pairs.contains(&("--device", "none")));
        assert!(
            cpu.contains(&"--no-repack".to_string()),
            "the CPU rung maps the model and keeps no second copy of it"
        );
    }

    #[test]
    fn the_gpu_rung_is_tried_only_when_the_server_lists_a_device() {
        let one = "Available devices:\n  Vulkan0: NVIDIA GeForce RTX 4090 (24138 MiB, 23370 MiB free)\n";
        assert_eq!(
            listed_devices(one),
            vec!["Vulkan0: NVIDIA GeForce RTX 4090 (24138 MiB, 23370 MiB free)"]
        );
        assert!(listed_devices("Available devices:\n").is_empty());
        assert!(listed_devices("load_backend: loaded CPU backend\nAvailable devices:\n\n").is_empty());
        assert!(listed_devices("").is_empty());
        assert_eq!(
            listed_devices("noise: x\nAvailable devices:\n  Metal: Apple M1 Max\n  Vulkan1: x\n").len(),
            2
        );
    }

    #[test]
    fn every_run_gets_a_key_of_its_own() {
        let (a, b) = (fresh_key(), fresh_key());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn a_cleanup_is_one_bounded_unsampled_chat() {
        let bytes = chat_request(
            "secret",
            "be a filter",
            "<transcript>\num \"hi\"\n</transcript>",
            97,
        );
        let text = String::from_utf8(bytes).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
        assert!(head.contains("Authorization: Bearer secret"));
        assert!(head.contains(&format!("Content-Length: {}", body.len())));
        let parsed: Value = serde_json::from_str(body).unwrap();
        assert_eq!(
            parsed["messages"][0],
            json!({"role": "system", "content": "be a filter"})
        );
        assert_eq!(
            parsed["messages"][1]["content"],
            "<transcript>\num \"hi\"\n</transcript>"
        );
        assert_eq!(
            (parsed["max_tokens"].as_u64(), parsed["temperature"].as_u64()),
            (Some(97), Some(0))
        );
        assert_eq!(parsed["stream"], false);
    }

    #[test]
    fn an_answer_is_its_text_and_a_refusal_is_its_reason() {
        let ok = br#"{"choices": [{"message": {"role": "assistant", "content": "Hello."}}]}"#;
        assert_eq!(chat_answer(200, ok), Ok("Hello.".to_string()));
        let denied = br#"{"error": {"code": 401, "message": "Invalid API Key"}}"#;
        assert_eq!(
            chat_answer(401, denied).unwrap_err(),
            "the cleanup server answered 401: Invalid API Key"
        );
        assert!(chat_answer(200, b"not json").is_err());
        assert!(chat_answer(200, br#"{"choices": []}"#).is_err());
    }

    #[test]
    fn a_response_is_read_whether_its_length_is_stated_or_chunked() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(body_of(plain), Ok((200, b"hello".to_vec())));
        let chunked = b"HTTP/1.1 503 Service Unavailable\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2\r\nlo\r\n0\r\n\r\n";
        assert_eq!(body_of(chunked), Ok((503, b"hello".to_vec())));
        assert!(body_of(b"HTTP/1.1 200 OK\r\n").is_err());
    }

    /// A stand-in for `llama-server`: it answers `/health` and one chat.
    fn stand_in(answer: &'static str, delay: Duration) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    return;
                };
                let mut buffer = [0u8; 8192];
                let n = stream.read(&mut buffer).unwrap_or(0);
                let asked = String::from_utf8_lossy(&buffer[..n]).to_string();
                std::thread::sleep(delay);
                let body = if asked.starts_with("GET /health") {
                    "{\"status\":\"ok\"}".to_string()
                } else {
                    json!({"choices": [{"message": {"content": answer}}]}).to_string()
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    #[test]
    fn an_exchange_returns_the_answer_or_gives_up_at_the_deadline() {
        let port = stand_in("Hello.", Duration::ZERO);
        assert_eq!(
            get(port, "/health", Duration::from_secs(2)).map(|(s, _)| s),
            Ok(200)
        );
        let (status, body) = exchange(port, &chat_request("k", "s", "u", 8), Duration::from_secs(2)).unwrap();
        assert_eq!(chat_answer(status, &body), Ok("Hello.".to_string()));

        let slow = stand_in("late", Duration::from_millis(600));
        let started = Instant::now();
        let outcome = exchange(slow, &chat_request("k", "s", "u", 8), Duration::from_millis(150));
        assert_eq!(outcome, Err("the deadline passed".to_string()));
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    struct Silent;

    impl Listener for Silent {
        fn ready(&self, _landing: Landing, _load: Duration) {}

        fn failed(&self, _detail: &str) {}
    }

    #[test]
    fn with_no_model_resident_cleanup_hands_back_the_raw_text() {
        let session = CleanupSession::new(
            request("auto"),
            Arc::new(Silent),
            std::env::temp_dir().join("cadent-test-llama.log"),
        );
        assert_eq!(session.clean("um hello there"), "um hello there");
        assert!(!session.resident() && session.landed().is_none());
        session.release();
    }

    #[test]
    fn a_missing_model_or_server_is_an_error_that_names_it() {
        let wanted = AtomicBool::new(true);
        let log = std::env::temp_dir().join(format!("cadent-test-llama-{}.log", std::process::id()));
        let missing = Server::start(&request("cpu"), Landing::Cpu, &log, &wanted)
            .err()
            .unwrap();
        assert!(missing.starts_with("cleanup model not found: "), "{missing}");
    }
}
