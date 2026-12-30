//! macOS records every framework the crate's dependencies ask for in every
//! executable, used or not. The resident process uses nothing of the speech
//! runtime, so its link drops the libraries it never calls, and Metal and
//! Accelerate are not loaded into it.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bin=cadent=-Wl,-dead_strip_dylibs");
    }
}
