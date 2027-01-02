//! Cadent's General settings page in `slint`, drawn in software.
//!
//! Evidence for one question: which toolkit the on-demand settings window
//! should use. It is the page only; nothing it shows is saved.
//!
//! `cadent-settings-slint [light|dark|contrast] [seconds-to-stay-open]`

#![cfg_attr(windows, windows_subsystem = "windows")]

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let theme = args.first().cloned().unwrap_or_else(|| "dark".into());
    let stay = args.get(1).and_then(|s| s.parse::<u64>().ok());
    let window = General::new()?;
    window.set_theme(theme.into());
    if let Some(seconds) = stay {
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_secs(seconds),
            || {
                let _ = slint::quit_event_loop();
            },
        );
        std::mem::forget(timer);
    }
    window.run()
}
