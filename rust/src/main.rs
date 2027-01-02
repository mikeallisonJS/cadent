//! `cadent`: the resident process. The other arguments are test drivers.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
fn driver(args: &[String]) -> Option<i32> {
    use cadent::platform;
    let pid = || args.get(1).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    match args.first().map(String::as_str) {
        Some("leash") => Some(platform::linux::leash(pid())),
        Some("live") => Some(platform::live::run()),
        Some("microphones") => {
            for name in cadent::audio::input_devices() {
                println!("{name}");
            }
            Some(0)
        }
        Some("x11-shot") => Some(platform::live::x11_shot(
            args.get(1).map(String::as_str).unwrap_or(""),
            args.get(2).map(String::as_str).unwrap_or("shot.ppm"),
        )),
        Some("signal") => Some(platform::linux::raise(
            pid(),
            args.get(2).map(String::as_str).unwrap_or(""),
        )),
        Some("desktop-entry") => {
            let executable = args.get(1).map(String::as_str).unwrap_or("cadent");
            print!(
                "{}",
                platform::linux::launcher_text(
                    executable,
                    platform::portal::APP_ID,
                    platform::linux::LAUNCHER_NAME
                )
            );
            Some(0)
        }
        Some("tray-host") => {
            println!("{}", platform::tray_host_present());
            Some(0)
        }
        Some("virtual-keyboard") => Some(platform::virtual_keyboard::drive(&args[1..])),
        Some("press-keys") => Some(platform::portal_input::press_keys(
            args.get(1)
                .map(String::as_str)
                .unwrap_or(platform::WAYLAND_DEFAULT_COMBO),
            std::time::Duration::from_millis(args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1500)),
        )),
        _ => None,
    }
}

#[cfg(windows)]
fn driver(args: &[String]) -> Option<i32> {
    use cadent::platform::win32::testing;
    use std::time::Duration;
    let number = |index: usize| args.get(index).and_then(|v| v.parse::<u64>().ok());
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("signal"), Some(pid)) => Some(testing::raise(
            pid.parse().unwrap_or(0),
            args.get(2).map(String::as_str).unwrap_or(""),
        )),
        (Some("press-keys"), Some(combo)) => Some(testing::press_keys(
            combo,
            Duration::from_millis(number(2).unwrap_or(1500)),
            number(3).unwrap_or(0) as u32,
        )),
        (Some("text-target"), Some(log)) => Some(testing::text_target(
            log.into(),
            Duration::from_secs(number(2).unwrap_or(30)),
            number(3).unwrap_or(120) as f64,
        )),
        (Some("input-devices"), _) => {
            for name in cadent::audio::input_devices() {
                println!("{name}");
            }
            Some(0)
        }
        (Some("known-input-devices"), _) => {
            for name in cadent::platform::win32::microphone::known_microphones() {
                println!("{name}");
            }
            Some(0)
        }
        (Some("idle-seconds"), _) => {
            println!("{:.1}", testing::idle_seconds());
            Some(0)
        }
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn driver(args: &[String]) -> Option<i32> {
    use cadent::platform::darwin::testing;
    use std::time::Duration;
    let number = |index: usize| args.get(index).and_then(|v| v.parse::<u64>().ok());
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("press-keys"), Some(combo)) => Some(testing::press_keys(
            combo,
            Duration::from_millis(number(2).unwrap_or(1500)),
            number(3).unwrap_or(0) as i32,
        )),
        (Some("text-target"), Some(log)) => Some(testing::text_target(
            log.into(),
            Duration::from_secs(number(2).unwrap_or(30)),
            number(3).unwrap_or(120) as f64,
        )),
        (Some("idle-seconds"), _) => {
            println!("{:.1}", testing::idle_seconds());
            Some(0)
        }
        (Some("permissions"), _) => Some(testing::permissions()),
        (Some("pill-fade"), _) => Some(testing::pill_fade()),
        (Some("input-devices"), _) => {
            for name in cadent::audio::input_devices() {
                println!("{name}");
            }
            Some(0)
        }
        (Some("data-dir"), _) => {
            println!("{}", cadent::config::data_dir().display());
            Some(0)
        }
        (Some("pointer-idle-seconds"), _) => {
            println!("{:.1}", testing::pointer_idle_seconds());
            Some(0)
        }
        (Some("clipboard"), Some(verb)) => Some(match (verb.as_str(), args.get(2)) {
            ("save", Some(file)) => testing::clipboard_save(std::path::Path::new(file)),
            ("restore", Some(file)) => testing::clipboard_restore(std::path::Path::new(file)),
            _ => testing::clipboard(verb),
        }),
        (Some("shown-check"), dir) => Some(testing::shown_check(dir.map(Into::into))),
        _ => None,
    }
}

/// `--data-dir <path>` names the data directory, as `CADENT_DATA_DIR` does.
/// A login entry uses it, since a login sets no variables.
fn take_data_dir(args: &mut Vec<String>) {
    if args.first().map(String::as_str) == Some("--data-dir") && args.len() >= 2 {
        std::env::set_var("CADENT_DATA_DIR", &args[1]);
        args.drain(..2);
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    take_data_dir(&mut args);
    if let Some(code) = cadent::platform::helper(&args) {
        std::process::exit(code);
    }
    let code = match (driver(&args), args.first()) {
        (Some(code), _) => code,
        (None, Some(other)) => {
            eprintln!("cadent: unknown argument {other:?}");
            2
        }
        (None, None) => cadent::resident::run(),
    };
    std::process::exit(code);
}
