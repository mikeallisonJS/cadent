//! `cadent`: the resident process. `cadent press-keys` is a test driver.

use cadent::platform;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("press-keys") => platform::portal_input::press_keys(
            args.get(1)
                .map(String::as_str)
                .unwrap_or(platform::WAYLAND_DEFAULT_COMBO),
            std::time::Duration::from_millis(args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1500)),
        ),
        Some(other) => {
            eprintln!("cadent: unknown argument {other:?}");
            2
        }
        None => cadent::resident::run(),
    };
    std::process::exit(code);
}
