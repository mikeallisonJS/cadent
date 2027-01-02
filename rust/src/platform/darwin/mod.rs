//! The macOS platform: every AppKit and CoreGraphics call the resident
//! process makes.
//!
//! `cadent/platform/darwin.py`, ported against the same ADRs. macOS pastes
//! by default and never falls back to typing by itself (ADR 0001); it asks
//! for one permission, Accessibility (ADR 0002); an app is named by its
//! bundle identifier (ADR 0004); and the menu bar paints the mark (ADR 0006).

mod ffi;
mod focus;
mod input;
pub mod leash;
pub mod login;
pub mod microphone;
pub mod notices;
mod overlay;
mod pasteboard;
pub mod shell;
pub mod testing;

use super::{capabilities_for, Capabilities, Platform, Tier};
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType,
};
use objc2_foundation::NSPoint;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// ADR 0012: one timer watches the grant, so the tray says so the moment it
/// lands or goes.
const GRANT_POLL: Duration = Duration::from_secs(2);

pub(crate) fn capabilities() -> Capabilities {
    Capabilities {
        injection_rungs: vec!["paste", "type"],
        default_strategy: "clipboard",
        health_poll: GRANT_POLL,
        ..capabilities_for(Tier::Whole, true, None)
    }
}

pub fn create() -> Result<Platform, String> {
    Ok(Platform {
        capabilities: capabilities(),
        keyboard: Arc::new(input::DarwinKeyboard),
        clipboard: Arc::new(pasteboard::DarwinClipboard),
        focused_app: Arc::new(focus::DarwinFocusedApp),
        hotkey_tap: Arc::new(input::DarwinHotkeyTap::default()),
        pill: Some(Arc::new(overlay::DarwinPill)),
        tray_ink_is_dark: false,
    })
}

/// Signals the resident loop waits for must be blocked on the main thread
/// too, or macOS delivers them there and the process dies with its worker's
/// model open.
fn block_resident_signals() {
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [
            libc::SIGTERM,
            libc::SIGINT,
            libc::SIGUSR1,
            libc::SIGUSR2,
            libc::SIGWINCH,
            libc::SIGURG,
            libc::SIGIO,
            libc::SIGVTALRM,
            libc::SIGPROF,
            libc::SIGXCPU,
            libc::SIGXFSZ,
            login::SHOW_SIGNAL,
            login::ABOUT_SIGNAL,
        ] {
            libc::sigaddset(&mut set, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
}

/// End `NSApplication::run`. It only looks at its stop flag after an event,
/// so one is posted behind it.
pub(crate) fn stop_app(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    let wake =
        NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            0,
            0,
            0,
        );
    if let Some(wake) = wake {
        app.postEvent_atStart(&wake, true);
    }
}

/// AppKit owns the main thread: the status item, its menu and the pill all
/// live there. The resident loop runs beside it, and when it returns the app
/// stops. Called off the main thread there is no AppKit to run, so the loop
/// runs where it is.
pub fn host(resident_loop: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    let Some(mtm) = MainThreadMarker::new() else {
        return resident_loop();
    };
    block_resident_signals();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let code = Arc::new(AtomicI32::new(0));
    let reported = code.clone();
    let spawned = std::thread::Builder::new()
        .name("cadent-resident".into())
        .spawn(move || {
            reported.store(resident_loop(), Ordering::SeqCst);
            DispatchQueue::main().exec_async(|| {
                if let Some(mtm) = MainThreadMarker::new() {
                    stop_app(mtm);
                }
            });
        });
    if let Err(e) = spawned {
        crate::warn!("could not start the resident loop: {e}");
        return 1;
    }
    app.run();
    code.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inject::{resolve_override, Injector, Outcome};
    use crate::platform::{Clipboard, FocusedApp, Keyboard, PASTE_CHORD};
    use std::sync::Mutex;

    #[test]
    fn macos_pastes_first_and_never_falls_back_by_itself() {
        let caps = capabilities();
        assert_eq!(caps.tier, Tier::Whole);
        assert_eq!(caps.injection_rungs, vec!["paste", "type"]);
        assert_eq!(caps.default_strategy, "clipboard");
        assert!(!caps.chords_need_key);
        assert!(caps.notes.is_empty());
        assert_eq!(PASTE_CHORD, "cmd+v");
        assert_eq!(
            resolve_override("com.apple.Terminal", &[], caps.default_strategy).strategy,
            "clipboard"
        );
    }

    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<String>>,
        clipboard: Mutex<(Option<String>, u64)>,
        typing_fails: bool,
    }

    impl Keyboard for Fake {
        fn send_text(&self, text: &str) -> Result<bool, String> {
            if self.typing_fails {
                return Err("refused".into());
            }
            self.log.lock().unwrap().push(format!("type:{text}"));
            Ok(true)
        }

        fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
            let codes: Vec<u16> = keys
                .iter()
                .filter_map(|k| crate::keys::mac_keycode_for_keysym(*k))
                .collect();
            self.log.lock().unwrap().push(format!("chord:{codes:?}"));
            Ok(())
        }

        fn modifiers_down(&self) -> bool {
            false
        }
    }

    impl Clipboard for Fake {
        fn get_text(&self) -> Option<String> {
            self.clipboard.lock().unwrap().0.clone()
        }

        fn set_text(&self, text: &str, exclude: bool) -> Result<(), String> {
            let mut clip = self.clipboard.lock().unwrap();
            *clip = (Some(text.to_string()), clip.1 + 1);
            self.log.lock().unwrap().push(format!("set:{text}:{exclude}"));
            Ok(())
        }

        fn sequence_number(&self) -> u64 {
            self.clipboard.lock().unwrap().1
        }
    }

    impl FocusedApp for Fake {
        fn name(&self) -> String {
            "com.example.app".into()
        }

        fn permission_granted(&self) -> bool {
            true
        }
    }

    fn injector(fake: &Arc<Fake>, overrides: Vec<crate::config::AppOverride>) -> Injector {
        let capabilities = capabilities();
        Injector {
            overrides,
            default_strategy: capabilities.default_strategy.to_string(),
            capabilities,
            keyboard: fake.clone(),
            clipboard: fake.clone(),
            focused_app: fake.clone(),
            modifier_timeout: Duration::from_millis(50),
        }
    }

    fn rule(process: &str, strategy: &str) -> crate::config::AppOverride {
        crate::config::AppOverride {
            settle_delay_ms: 0,
            ..crate::config::AppOverride::new(process, strategy)
        }
    }

    #[test]
    fn the_default_is_cmd_v_then_the_clipboard_put_back() {
        let fake = Arc::new(Fake::default());
        fake.clipboard.lock().unwrap().0 = Some("mine".into());
        let inj = injector(&fake, vec![rule("com.example.app", "clipboard")]);
        assert_eq!(inj.insert("hello", "com.example.app").outcome, Outcome::Inserted);
        assert_eq!(
            *fake.log.lock().unwrap(),
            vec!["set:hello:true", "chord:[55, 9]", "set:mine:false"]
        );
    }

    #[test]
    fn an_override_matches_the_bundle_id_whatever_its_case() {
        let fake = Arc::new(Fake::default());
        let inj = injector(&fake, vec![rule("COM.Example.App", "type")]);
        let result = inj.insert("hello", "com.example.app");
        assert_eq!(result.outcome, Outcome::Inserted);
        assert_eq!(*fake.log.lock().unwrap(), vec!["type:hello"]);
    }

    #[test]
    fn typing_that_fails_is_never_turned_into_a_paste() {
        let fake = Arc::new(Fake {
            typing_fails: true,
            ..Fake::default()
        });
        let inj = injector(&fake, vec![rule("com.example.app", "type")]);
        let result = inj.insert("hello", "com.example.app");
        assert_eq!(result.outcome, Outcome::Failed);
        assert!(result.on_clipboard);
        assert_eq!(*fake.log.lock().unwrap(), vec!["set:hello:false"]);
    }
}
