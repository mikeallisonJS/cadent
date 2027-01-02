//! A timestamped line logger: stderr, and `cadent-rs.log` in the data directory.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static SINK: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn init(path: &Path) {
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let _ = SINK.set(Mutex::new(file));
}

pub fn write(level: &str, message: std::fmt::Arguments) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let line = format!(
        "{}.{:03} {} {}\n",
        now.as_secs(),
        now.subsec_millis(),
        level,
        message
    );
    eprint!("{line}");
    if let Some(sink) = SINK.get() {
        if let Ok(mut guard) = sink.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.write_all(line.as_bytes());
            }
        }
    }
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => { $crate::log::write("INFO", format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => { $crate::log::write("WARN", format_args!($($arg)*)) };
}
