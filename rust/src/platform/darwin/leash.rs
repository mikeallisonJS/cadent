//! Tying a child's life to this process's, which macOS has no call for.
//!
//! Windows puts the child in a job that dies with its owner. macOS has
//! nothing of the kind, and a process killed outright runs no code of its
//! own, so a third process holds the leash: a copy of this executable that
//! reads a pipe whose other end only the resident process holds. However the
//! resident process ends, the pipe closes, and the copy kills the child.
//!
//! The child is killed and never asked to quit, because llama.cpp aborts in
//! its own teardown when it exits with a Metal model open.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The argument that turns the executable into a leash holder.
pub const ARGUMENT: &str = "hold-leash";

/// When a process started, which with its pid names it for good: a pid is
/// used again, a pid and a start time are not.
fn started_at(pid: i32) -> Option<(u64, u64)> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let read = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    (read == size).then_some((info.pbi_start_tvsec, info.pbi_start_tvusec))
}

/// Kill `pid` if it is still the process that started at `born`.
fn kill_the_same_process(pid: i32, born: (u64, u64)) -> bool {
    if started_at(pid) != Some(born) {
        return false;
    }
    unsafe { libc::kill(pid, libc::SIGKILL) == 0 }
}

/// `cadent hold-leash <pid>`: wait for standard input to close, then kill
/// the process that `pid` named when this one started.
pub fn hold(pid: i32) -> i32 {
    let Some(born) = started_at(pid) else {
        return 1;
    };
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let mut pipe = std::io::stdin().lock();
    let mut byte = [0u8; 64];
    while matches!(pipe.read(&mut byte), Ok(n) if n > 0) {}
    kill_the_same_process(pid, born);
    0
}

/// How often the resident process looks whether its holder is still there.
const WATCH: Duration = Duration::from_millis(250);

fn start_holder(child_pid: u32) -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?)
        .arg(ARGUMENT)
        .arg(child_pid.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// The resident process's end of a leash. A holder that dies by itself is
/// replaced within a quarter of a second, so that killing the holder and
/// then the resident process does not leave the child behind. Dropped in the
/// ordinary way, the leash ends its holder first, so a child that was
/// already ended by hand is not killed a second time by pid.
struct Leash {
    let_go: Arc<AtomicBool>,
    holder: Arc<Mutex<Child>>,
}

impl Drop for Leash {
    fn drop(&mut self) {
        self.let_go.store(true, Ordering::SeqCst);
        if let Ok(mut holder) = self.holder.lock() {
            let _ = holder.kill();
            let _ = holder.wait();
        }
    }
}

fn keep_a_holder(child_pid: u32, let_go: Arc<AtomicBool>, holder: Arc<Mutex<Child>>) {
    while !let_go.load(Ordering::SeqCst) {
        std::thread::sleep(WATCH);
        let Ok(mut current) = holder.lock() else { return };
        if let_go.load(Ordering::SeqCst) {
            return;
        }
        if matches!(current.try_wait(), Ok(Some(_))) {
            match start_holder(child_pid) {
                Ok(replacement) => {
                    crate::warn!("platform: the cleanup child's leash holder was gone; another has it");
                    *current = replacement;
                }
                Err(e) => crate::warn!("platform: the leash holder could not be replaced: {e}"),
            }
        }
    }
}

/// Start a holder for `child`. `None` when one could not be started, and
/// then the child outlives a resident process that is killed outright.
pub fn adopt(child: &Child) -> Option<Box<dyn std::any::Any + Send>> {
    let child_pid = child.id();
    match start_holder(child_pid) {
        Ok(first) => {
            let (let_go, holder) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(first)));
            let (watching, watched) = (let_go.clone(), holder.clone());
            let _ = std::thread::Builder::new()
                .name("cadent-leash".into())
                .spawn(move || keep_a_holder(child_pid, watching, watched));
            Some(Box::new(Leash { let_go, holder }))
        }
        Err(e) => {
            crate::warn!("platform: a child could not be tied to this process: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_named_by_its_pid_and_its_start() {
        let mut sleeper = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = sleeper.id() as i32;
        let born = started_at(pid).expect("a running process has a start time");
        assert!(
            !kill_the_same_process(pid, (born.0 + 1, born.1)),
            "another start is another process"
        );
        assert!(sleeper.try_wait().unwrap().is_none());
        assert!(kill_the_same_process(pid, born));
        assert!(!sleeper.wait().unwrap().success());
        assert_eq!(started_at(pid), None, "a reaped process has no start time");
    }
}
