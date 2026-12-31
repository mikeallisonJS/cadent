//! Compiles the windows' markup into the program.
//!
//! On Linux the executable's relocations are packed, as the resident
//! process's and the speech worker's are (`../build.rs` says why).

fn main() {
    slint_build::compile("ui/app.slint").expect("the windows compile");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu")
    {
        println!("cargo:rustc-link-arg-bins=-Wl,-z,pack-relative-relocs");
    }
}
