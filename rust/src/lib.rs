//! Cadent's resident process, prototyped in Rust for Linux, Windows and macOS.
//!
//! Two executables share this library. `cadent` is the resident process: tray,
//! hotkey, microphone and injection, with no speech runtime linked into it.
//! `cadent-speech` is the worker that hosts the runtime, and the bench.

pub mod audio;
pub mod bench;
pub mod bring_over;
pub mod chord;
pub mod cleanup;
pub mod cleanup_server;
pub mod config;
pub mod facts;
pub mod fetch;
pub mod history;
pub mod inject;
pub mod jsonstore;
pub mod keys;
pub mod ledger;
pub mod link;
pub mod log;
pub mod metaphone;
pub mod models;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod paint;
pub mod pill;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod pilldraw;
pub mod pipeline;
pub mod platform;
pub mod recorder;
pub mod resident;
pub mod snippets;
pub mod speech;
pub mod store;
pub mod tray;
pub mod uihost;
pub mod vocabulary;
pub mod wav;
