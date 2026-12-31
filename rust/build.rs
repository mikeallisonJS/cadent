//! macOS records every framework the crate's dependencies ask for in every
//! executable, used or not. The resident process uses nothing of the speech
//! runtime, so its link drops the libraries it never calls, and Metal and
//! Accelerate are not loaded into it.
//!
//! Windows refuses to start a program whose libraries are not all there. The
//! speech worker names the Vulkan loader, which only a graphics driver
//! installs, so it is linked to load it on first use: a PC without one can
//! then start the worker and run it on the CPU.
//! `platform/win32/delayload.rs` answers when the load fails.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var_os("CARGO_FEATURE_VULKAN").is_some()
    {
        println!("cargo:rustc-link-arg-bin=cadent-speech=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-arg-bin=cadent-speech=delayimp.lib");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bin=cadent=-Wl,-dead_strip_dylibs");
    }
}
