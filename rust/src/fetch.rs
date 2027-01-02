//! One model file, downloaded so that it can be watched, stopped, resumed and
//! trusted.
//!
//! What today's `downloads.py` settled is kept: plain HTTP, one file at a
//! time, and a total known before the first byte so the reading never falls
//! back. Two things are new. A stopped or broken download leaves its bytes in
//! a `.part` file and the next attempt carries on from them, where today's
//! starts over. And the finished file is checked against the SHA-256 pinned
//! in `models.rs` before it takes its name; a file that fails the check is
//! deleted.
//!
//! The work runs in `cadent-speech fetch`, a child of the resident process,
//! so no HTTP or TLS code is ever loaded into the process that stays.

use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

impl Progress {
    /// Clamped, because a resumed download can over-count and 104% reads as a
    /// bug.
    pub fn percent(&self) -> u64 {
        (self.done * 100).checked_div(self.total).unwrap_or(0).min(100)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Cancelled,
    /// The bytes that arrived are not the file that was asked for.
    Corrupt(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failure::Cancelled => write!(f, "download cancelled"),
            Failure::Corrupt(detail) | Failure::Other(detail) => write!(f, "{detail}"),
        }
    }
}

fn other(error: impl std::fmt::Display) -> Failure {
    Failure::Other(error.to_string())
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

const CHUNK: usize = 1 << 16;
const REPORT_EVERY: Duration = Duration::from_millis(250);

/// How often a download that stops making progress is tried again, and how
/// long it waits first. The wait doubles each time.
#[derive(Debug, Clone, Copy)]
pub struct Retry {
    pub attempts: u32,
    pub pause: Duration,
}

/// Five tries in a row with nothing arriving, after 1, 2, 4 and 8 seconds.
/// A try that brings bytes starts the count again, so a line that keeps
/// dropping still finishes the file.
pub const RETRY: Retry = Retry {
    attempts: 5,
    pause: Duration::from_secs(1),
};

/// Download `url` to `dest`, carrying on by itself when the connection
/// drops: what has arrived is kept and the server is asked for the rest.
/// It gives up when `retry.attempts` tries in a row bring nothing, when the
/// file fails its checksum, or when it is cancelled.
pub fn fetch(
    url: &str,
    sha256: &str,
    size: u64,
    dest: &Path,
    cancelled: &AtomicBool,
    report: &mut dyn FnMut(Progress),
    retry: Retry,
) -> Result<(), Failure> {
    let arrived = |dest: &Path| std::fs::metadata(part_path(dest)).map(|m| m.len()).unwrap_or(0);
    let mut barren = 0u32;
    loop {
        let before = arrived(dest);
        let failure = match fetch_once(url, sha256, size, dest, cancelled, report) {
            Err(Failure::Other(failure)) => failure,
            settled => return settled,
        };
        barren = if arrived(dest) > before { 0 } else { barren + 1 };
        if barren >= retry.attempts.max(1) {
            return Err(Failure::Other(failure));
        }
        crate::warn!("download: {failure}; trying again");
        let wait = retry.pause * 2u32.pow((barren.max(1) - 1).min(6));
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(50).min(wait));
        }
    }
}

/// One try at downloading `url` to `dest`. Bytes already in the `.part` file
/// are kept and the server is asked for the rest; a server that sends the
/// whole file anyway is taken at its word and the part is started again.
pub fn fetch_once(
    url: &str,
    sha256: &str,
    size: u64,
    dest: &Path,
    cancelled: &AtomicBool,
    report: &mut dyn FnMut(Progress),
) -> Result<(), Failure> {
    let stop = || -> Result<(), Failure> {
        if cancelled.load(Ordering::Relaxed) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    };
    stop()?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(other)?;
    }
    let part = part_path(dest);
    let mut hasher = Sha256::new();
    let mut have = 0u64;
    if let Ok(mut existing) = File::open(&part) {
        let length = existing.metadata().map(|m| m.len()).unwrap_or(0);
        if length <= size {
            let mut buffer = vec![0u8; CHUNK];
            loop {
                stop()?;
                let n = existing.read(&mut buffer).map_err(other)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buffer[..n]);
                have += n as u64;
            }
        }
    }
    report(Progress {
        done: have,
        total: size,
    });

    if have < size {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .build()
            .into();
        let mut request = agent.get(url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().map_err(other)?;
        let resumed = response.status().as_u16() == 206;
        if !resumed {
            hasher = Sha256::new();
            have = 0;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&part)
            .map_err(other)?;
        let mut body = response.body_mut().as_reader();
        let mut buffer = vec![0u8; CHUNK];
        let mut last = Instant::now();
        loop {
            stop()?;
            let n = body.read(&mut buffer).map_err(other)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n]).map_err(other)?;
            hasher.update(&buffer[..n]);
            have += n as u64;
            if last.elapsed() >= REPORT_EVERY {
                last = Instant::now();
                report(Progress {
                    done: have,
                    total: size,
                });
            }
        }
        file.sync_all().map_err(other)?;
    }

    if have < size {
        return Err(Failure::Other(format!(
            "the connection closed at {have} of {size} bytes; what arrived is kept"
        )));
    }
    let digest = hex(&hasher.finalize());
    if have != size || !digest.eq_ignore_ascii_case(sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(Failure::Corrupt(format!(
            "{} did not match its checksum and was deleted",
            dest.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    std::fs::rename(&part, dest).map_err(other)?;
    report(Progress {
        done: size,
        total: size,
    });
    Ok(())
}

const EXIT_CANCELLED: i32 = 3;
const EXIT_CORRUPT: i32 = 4;

/// `cadent-speech fetch <url> <sha256> <size> <dest>`: progress on standard
/// output as `done total` lines, the reason for a failure on standard error.
pub fn run(args: &[String]) -> i32 {
    let (Some(url), Some(sha256), Some(size), Some(dest)) = (
        args.first(),
        args.get(1),
        args.get(2).and_then(|s| s.parse::<u64>().ok()),
        args.get(3),
    ) else {
        eprintln!("usage: cadent-speech fetch URL SHA256 SIZE DEST");
        return 2;
    };
    crate::platform::keep_full_speed();
    let never = AtomicBool::new(false);
    let mut out = std::io::stdout();
    let mut progress = |p: Progress| {
        let _ = writeln!(out, "{} {}", p.done, p.total);
        let _ = out.flush();
    };
    let outcome = fetch(url, sha256, size, Path::new(dest), &never, &mut progress, RETRY);
    match outcome {
        Ok(()) => 0,
        Err(failure) => {
            eprintln!("{failure}");
            match failure {
                Failure::Cancelled => EXIT_CANCELLED,
                Failure::Corrupt(_) => EXIT_CORRUPT,
                Failure::Other(_) => 1,
            }
        }
    }
}

/// A download running in a child process. Dropping the bytes on the floor is
/// never needed to stop one: `cancel` ends the child and the `.part` file
/// stays for next time.
pub struct Download {
    child: Child,
    cancelled: Arc<AtomicBool>,
}

/// What stops a download from another thread.
#[derive(Clone)]
pub struct Canceller {
    pid: u32,
    cancelled: Arc<AtomicBool>,
}

impl Canceller {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        crate::speech::session::kill(self.pid);
    }
}

impl Download {
    pub fn start(model: &crate::models::ModelFile, dest: &Path) -> Result<Download, String> {
        let mut command = Command::new(crate::speech::session::worker_executable()?);
        command
            .args(["fetch", &model.url(), model.sha256, &model.size.to_string()])
            .arg(dest)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::speech::session::detach(&mut command);
        let child = command
            .spawn()
            .map_err(|e| format!("could not start the downloader: {e}"))?;
        Ok(Download {
            child,
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn canceller(&self) -> Canceller {
        Canceller {
            pid: self.child.id(),
            cancelled: self.cancelled.clone(),
        }
    }

    /// Follow the download to its end, reporting as it goes.
    pub fn wait(mut self, report: &mut dyn FnMut(Progress)) -> Result<(), Failure> {
        if let Some(out) = self.child.stdout.take() {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let mut numbers = line.split(' ').filter_map(|n| n.parse::<u64>().ok());
                if let (Some(done), Some(total)) = (numbers.next(), numbers.next()) {
                    report(Progress { done, total });
                }
            }
        }
        let mut reason = String::new();
        if let Some(mut err) = self.child.stderr.take() {
            let _ = err.read_to_string(&mut reason);
        }
        let status = self.child.wait().map_err(other)?;
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let reason = reason
            .trim()
            .lines()
            .last()
            .unwrap_or("the downloader stopped")
            .to_string();
        match status.code() {
            Some(0) => Ok(()),
            Some(EXIT_CANCELLED) => Err(Failure::Cancelled),
            Some(EXIT_CORRUPT) => Err(Failure::Corrupt(reason)),
            _ => Err(Failure::Other(reason)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A server for one file. It honours `Range` unless told to ignore it,
    /// and can hang up after a number of bytes.
    struct Server {
        url: String,
        ranges: Arc<Mutex<Vec<Option<u64>>>>,
    }

    fn serve(content: Vec<u8>, honour_range: bool, hang_up_after: Option<usize>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let seen = ranges.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut from = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        from = range.trim().trim_end_matches('-').parse::<u64>().ok();
                    }
                }
                seen.lock().unwrap().push(from);
                let start = from.filter(|_| honour_range).unwrap_or(0) as usize;
                let body = &content[start.min(content.len())..];
                let head = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\n",
                        content.len() - 1,
                        content.len()
                    )
                } else {
                    "HTTP/1.1 200 OK\r\n".to_string()
                };
                let _ = write!(
                    stream,
                    "{head}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body[..hang_up_after.unwrap_or(body.len()).min(body.len())]);
            }
        });
        Server { url, ranges }
    }

    fn content() -> Vec<u8> {
        (0..300_000u32).map(|i| (i * 31 % 251) as u8).collect()
    }

    fn checksum(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-fetch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("models").join("model.gguf")
    }

    fn get(server: &Server, dest: &Path, sha: &str, size: u64) -> (Result<(), Failure>, Vec<Progress>) {
        let mut readings = Vec::new();
        let outcome = fetch_once(&server.url, sha, size, dest, &AtomicBool::new(false), &mut |p| {
            readings.push(p)
        });
        (outcome, readings)
    }

    #[test]
    fn a_whole_file_arrives_is_checked_and_takes_its_name() {
        let bytes = content();
        let server = serve(bytes.clone(), true, None);
        let dest = scratch("whole");
        let (outcome, readings) = get(&server, &dest, &checksum(&bytes), bytes.len() as u64);
        assert_eq!(outcome, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
        assert!(!part_path(&dest).exists());
        assert_eq!(readings.first().unwrap().done, 0);
        assert_eq!(readings.last().unwrap().percent(), 100);
        assert!(readings.windows(2).all(|w| w[0].done <= w[1].done));
    }

    #[test]
    fn a_broken_download_keeps_what_arrived_and_the_next_one_asks_only_for_the_rest() {
        let bytes = content();
        let dest = scratch("resume");
        let flaky = serve(bytes.clone(), true, Some(100_000));
        let (outcome, _) = get(&flaky, &dest, &checksum(&bytes), bytes.len() as u64);
        assert!(matches!(outcome, Err(Failure::Other(_))), "{outcome:?}");
        assert!(!dest.exists());
        assert_eq!(std::fs::metadata(part_path(&dest)).unwrap().len(), 100_000);

        let steady = serve(bytes.clone(), true, None);
        let (outcome, readings) = get(&steady, &dest, &checksum(&bytes), bytes.len() as u64);
        assert_eq!(outcome, Ok(()));
        assert_eq!(*steady.ranges.lock().unwrap(), vec![Some(100_000)]);
        assert_eq!(readings.first().unwrap().done, 100_000);
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
    }

    #[test]
    fn a_server_that_ignores_the_range_starts_the_file_again() {
        let bytes = content();
        let dest = scratch("norange");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(part_path(&dest), &bytes[..50_000]).unwrap();
        let server = serve(bytes.clone(), false, None);
        assert_eq!(
            get(&server, &dest, &checksum(&bytes), bytes.len() as u64).0,
            Ok(())
        );
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
    }

    #[test]
    fn a_file_that_fails_its_checksum_is_deleted_and_never_takes_its_name() {
        let bytes = content();
        let dest = scratch("corrupt");
        let server = serve(bytes.clone(), true, None);
        let (outcome, _) = get(&server, &dest, &checksum(b"something else"), bytes.len() as u64);
        assert!(matches!(outcome, Err(Failure::Corrupt(_))), "{outcome:?}");
        assert!(!dest.exists() && !part_path(&dest).exists());

        std::fs::write(part_path(&dest), vec![7u8; 50_000]).unwrap();
        let (outcome, _) = get(&server, &dest, &checksum(&bytes), bytes.len() as u64);
        assert!(
            matches!(outcome, Err(Failure::Corrupt(_))),
            "a part that is not the file's start"
        );
        assert!(!part_path(&dest).exists());
    }

    #[test]
    fn a_part_that_is_already_whole_is_checked_without_asking_the_server() {
        let bytes = content();
        let dest = scratch("complete");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(part_path(&dest), &bytes).unwrap();
        let outcome = fetch(
            "http://127.0.0.1:9/unreachable",
            &checksum(&bytes),
            bytes.len() as u64,
            &dest,
            &AtomicBool::new(false),
            &mut |_| {},
            RETRY,
        );
        assert_eq!(outcome, Ok(()));
        assert!(dest.exists());
    }

    #[test]
    fn a_cancelled_download_fetches_nothing() {
        let dest = scratch("cancel");
        let outcome = fetch(
            "http://127.0.0.1:9/unreachable",
            "",
            10,
            &dest,
            &AtomicBool::new(true),
            &mut |_| {},
            RETRY,
        );
        assert_eq!(outcome, Err(Failure::Cancelled));
        assert_eq!(
            Progress {
                done: 130,
                total: 100
            }
            .percent(),
            100
        );
    }

    const QUICK: Retry = Retry {
        attempts: 3,
        pause: Duration::from_millis(5),
    };

    #[test]
    fn a_connection_that_keeps_dropping_still_finishes_the_file_in_one_run() {
        let bytes = content();
        let dest = scratch("retry");
        let flaky = serve(bytes.clone(), true, Some(100_000));
        let outcome = fetch(
            &flaky.url,
            &checksum(&bytes),
            bytes.len() as u64,
            &dest,
            &AtomicBool::new(false),
            &mut |_| {},
            QUICK,
        );
        assert_eq!(outcome, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
        assert_eq!(
            *flaky.ranges.lock().unwrap(),
            vec![None, Some(100_000), Some(200_000)],
            "each try asks only for what is missing"
        );
    }

    #[test]
    fn a_server_that_sends_nothing_is_given_up_on_after_a_few_tries() {
        let bytes = content();
        let dest = scratch("barren");
        let dead = serve(bytes.clone(), true, Some(0));
        let outcome = fetch(
            &dead.url,
            &checksum(&bytes),
            bytes.len() as u64,
            &dest,
            &AtomicBool::new(false),
            &mut |_| {},
            QUICK,
        );
        assert!(matches!(outcome, Err(Failure::Other(_))), "{outcome:?}");
        assert_eq!(dead.ranges.lock().unwrap().len(), 3);
        assert!(!dest.exists());
    }

    #[test]
    fn a_file_that_fails_its_checksum_is_not_fetched_again() {
        let bytes = content();
        let dest = scratch("corrupt-once");
        let server = serve(bytes.clone(), true, None);
        let outcome = fetch(
            &server.url,
            &"0".repeat(64),
            bytes.len() as u64,
            &dest,
            &AtomicBool::new(false),
            &mut |_| {},
            QUICK,
        );
        assert!(matches!(outcome, Err(Failure::Corrupt(_))), "{outcome:?}");
        assert_eq!(server.ranges.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_cancel_while_waiting_to_try_again_stops_at_once() {
        let bytes = content();
        let dest = scratch("cancel-wait");
        let dead = serve(bytes.clone(), true, Some(0));
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let outcome = fetch(
            &dead.url,
            &checksum(&bytes),
            bytes.len() as u64,
            &dest,
            &cancelled,
            &mut |_| {},
            Retry {
                attempts: 5,
                pause: Duration::from_secs(30),
            },
        );
        assert_eq!(outcome, Err(Failure::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
