//! Cadent's resident process, prototyped in Rust for Linux, Windows and macOS.
//!
//! Two executables share this library. `cadent` is the resident process: tray,
//! hotkey, microphone and injection, with no speech runtime linked into it.
//! `cadent-speech` is the worker that hosts the runtime, and the bench.

pub mod audio;
pub mod bench;
pub mod chord;
pub mod cleanup;
pub mod cleanup_server;
pub mod config;
pub mod fetch;
pub mod history;
pub mod inject;
pub mod keys;
pub mod ledger;
pub mod log;
pub mod metaphone;
pub mod models;
pub mod pill;
pub mod pipeline;
pub mod platform;
pub mod resident;
pub mod snippets;
pub mod speech;
pub mod store;
pub mod tray;
pub mod vocabulary;
pub mod wav;
