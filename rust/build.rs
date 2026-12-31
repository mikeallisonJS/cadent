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
//!
//! Linux refuses the same way, and has no late loading to ask the linker
//! for. There the worker defines the few Vulkan functions the engine names
//! and loads the loader itself (`platform/late_vulkan.rs`); what is done
//! here is keeping those definitions out of what the executable publishes.

/// The Vulkan functions `src/bin/cadent-speech.rs` defines on Linux so that
/// the worker is not linked against the loader. The linker would otherwise
/// publish them from the executable, because a library on its command line
/// has functions of the same names, and the loader, once it is loaded,
/// could then find the worker's four in place of its own.
const KEPT_TO_THE_WORKER: &str =
    "{ local: vkGetInstanceProcAddr; vkGetDeviceProcAddr; vkGetPhysicalDeviceFeatures2; vkCmdCopyBuffer; };\n";

/// A position-independent executable is relocated as it starts, and the
/// list of places to relocate is most of a megabyte in each of Cadent's.
/// Packed, it is a few kilobytes. glibc reads the packed form from 2.36,
/// which is under the floor of 2.39 that ADR 0011 sets.
const PACKED_RELOCATIONS: &str = "-Wl,-z,pack-relative-relocs";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let linux = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux");
    if linux && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        println!("cargo:rustc-link-arg-bins={PACKED_RELOCATIONS}");
    }
    if linux && std::env::var_os("CARGO_FEATURE_VULKAN").is_some() {
        let script = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default())
            .join("kept-to-the-worker.map");
        if std::fs::write(&script, KEPT_TO_THE_WORKER).is_ok() {
            println!(
                "cargo:rustc-link-arg-bin=cadent-speech=-Wl,--version-script={}",
                script.display()
            );
        }
    }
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
