//! Cadent's resident process, prototyped in Rust for Linux, Windows and macOS.
//!
//! Two executables share this library. `cadent` is the resident process: tray,
//! hotkey, microphone and injection, with no speech runtime linked into it.
//! `cadent-speech` is the worker that hosts the runtime, and the bench.

pub mod audio;
pub mod bench;
pub mod chord;
pub mod config;
pub mod inject;
pub mod keys;
pub mod log;
pub mod platform;
pub mod resident;
pub mod speech;
pub mod tray;
pub mod wav;
