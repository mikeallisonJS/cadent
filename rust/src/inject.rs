//! Insert text into the focused window: the injection ladder, as policy.
//!
//! `cadent/inject.py`, ported. The platform's default rung order is data: on
//! X11 typing falls through to paste; on the Wayland tiers paste is first and
//! never falls through to typing. Total failure leaves the transcript on the
//! clipboard without the exclusion hint, so it can be pasted by hand.

use crate::config::{canonical_strategy, AppOverride, INJECTION_STRATEGIES};
use crate::keys::parse_paste_chord;
use crate::platform::{Capabilities, Clipboard, FocusedApp, Keyboard, PASTE_CHORD};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Inserted,
    Fallback,
    NotifyOnly,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectionResult {
    pub outcome: Outcome,
    pub on_clipboard: bool,
    pub detail: String,
    pub typing_failed: bool,
}

impl InjectionResult {
    fn of(outcome: Outcome) -> Self {
        InjectionResult {
            outcome,
            on_clipboard: false,
            detail: String::new(),
            typing_failed: false,
        }
    }
}

/// The override for an app (case-insensitive first match), else the default.
pub fn resolve_override(app_name: &str, overrides: &[AppOverride], default_strategy: &str) -> AppOverride {
    let name = app_name.to_lowercase();
    for item in overrides {
        if item.process.to_lowercase() == name
            && INJECTION_STRATEGIES.contains(&canonical_strategy(&item.strategy))
        {
            return item.clone();
        }
    }
    let default = canonical_strategy(default_strategy);
    let default = if INJECTION_STRATEGIES.contains(&default) {
        default
    } else {
        "type"
    };
    AppOverride::new(if name.is_empty() { "*" } else { &name }, default)
}

/// Auto-learn: after typing failed in an app and the paste that followed
/// worked, remember to paste there. Any entry already naming the app, written
/// by hand or learned, blocks it, so a hand-written rule always wins.
pub fn learn_override(app_name: &str, overrides: &[AppOverride]) -> Option<AppOverride> {
    let name = app_name.to_lowercase();
    if name.is_empty() || name == "unknown" {
        return None;
    }
    if overrides.iter().any(|o| o.process.to_lowercase() == name) {
        return None;
    }
    Some(AppOverride {
        learned: true,
        ..AppOverride::new(&name, "clipboard")
    })
}

/// `text` in pieces of at most `max_units` UTF-16 units, which is how
/// `chunk_size` is counted. A piece ends one unit early before it would cut
/// a surrogate pair in two.
pub fn utf16_chunks(text: &str, max_units: usize) -> Vec<&str> {
    let mut chunks = Vec::new();
    let (mut start, mut units) = (0, 0);
    for (index, c) in text.char_indices() {
        if units > 0 && units + c.len_utf16() > max_units {
            chunks.push(&text[start..index]);
            (start, units) = (index, 0);
        }
        units += c.len_utf16();
    }
    if start < text.len() {
        chunks.push(&text[start..]);
    }
    chunks
}

pub struct Injector {
    pub overrides: Vec<AppOverride>,
    pub default_strategy: String,
    pub capabilities: Capabilities,
    pub keyboard: Arc<dyn Keyboard>,
    pub clipboard: Arc<dyn Clipboard>,
    pub focused_app: Arc<dyn FocusedApp>,
    pub modifier_timeout: Duration,
}

impl Injector {
    pub fn focused_app_name(&self) -> String {
        self.focused_app.name()
    }

    pub fn insert(&self, text: &str, app_name: &str) -> InjectionResult {
        if text.is_empty() {
            return InjectionResult::of(Outcome::Inserted);
        }
        let item = resolve_override(app_name, &self.overrides, &self.default_strategy);
        let strategy = canonical_strategy(&item.strategy);
        if strategy == "notify-only" {
            return InjectionResult {
                detail: "app is configured notify-only".into(),
                ..InjectionResult::of(Outcome::NotifyOnly)
            };
        }
        if let Some(blocked) = self.focused_app.injection_blocked() {
            return InjectionResult {
                detail: blocked,
                ..InjectionResult::of(Outcome::NotifyOnly)
            };
        }
        let released = self.wait_modifiers_released();
        if strategy == "type" {
            let fall_through = self
                .capabilities
                .injection_rungs
                .iter()
                .skip(1)
                .any(|r| *r == "paste");
            let mut typing_failed = false;
            if released {
                match self.type_text(text, &item) {
                    Ok(true) => return InjectionResult::of(Outcome::Inserted),
                    Ok(false) => typing_failed = true,
                    Err(e) => {
                        crate::warn!("inject: typing failed: {e}");
                        typing_failed = true;
                    }
                }
            }
            if !fall_through {
                return self.last_resort(text);
            }
            return match self.clipboard_paste(text, &item) {
                Ok(()) => InjectionResult {
                    typing_failed,
                    ..InjectionResult::of(Outcome::Fallback)
                },
                Err(_) => self.last_resort(text),
            };
        }
        match self.clipboard_paste(text, &item) {
            Ok(()) => InjectionResult::of(Outcome::Inserted),
            Err(e) => {
                crate::warn!("inject: paste failed: {e}");
                self.last_resort(text)
            }
        }
    }

    /// Leave the transcript on the clipboard, with no exclusion hint.
    pub fn last_resort(&self, text: &str) -> InjectionResult {
        match self.clipboard.set_text(text, false) {
            Ok(()) => InjectionResult {
                on_clipboard: true,
                detail: "insertion failed; transcript on clipboard".into(),
                ..InjectionResult::of(Outcome::Failed)
            },
            Err(_) => InjectionResult {
                detail: "insertion and clipboard both failed".into(),
                ..InjectionResult::of(Outcome::Failed)
            },
        }
    }

    fn wait_modifiers_released(&self) -> bool {
        let deadline = Instant::now() + self.modifier_timeout;
        while Instant::now() < deadline {
            if !self.keyboard.modifiers_down() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn type_text(&self, text: &str, item: &AppOverride) -> Result<bool, String> {
        if item.chunk_size == 0 {
            return self.keyboard.send_text(text);
        }
        for chunk in utf16_chunks(text, item.chunk_size) {
            if !self.keyboard.send_text(chunk)? {
                return Ok(false);
            }
            if item.chunk_delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(item.chunk_delay_ms));
            }
        }
        Ok(true)
    }

    fn clipboard_paste(&self, text: &str, item: &AppOverride) -> Result<(), String> {
        let saved = if item.effective_restore_clipboard() {
            self.clipboard.get_text()
        } else {
            None
        };
        self.clipboard.set_text(text, true)?;
        let after_set = self.clipboard.sequence_number();
        let chord = if item.paste_chord.is_empty() {
            PASTE_CHORD
        } else {
            &item.paste_chord
        };
        let mut keys = parse_paste_chord(chord);
        if keys.is_empty() {
            keys = parse_paste_chord(PASTE_CHORD);
        }
        self.keyboard.send_chord(&keys)?;
        std::thread::sleep(Duration::from_millis(item.settle_delay_ms));
        if let Some(saved) = saved {
            if self.clipboard.sequence_number() == after_set {
                self.clipboard.set_text(&saved, false)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{capabilities_for, Paste, Tier};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<String>>,
        clipboard: Mutex<(Option<String>, u64)>,
        typing_fails: bool,
        foreign_copy_on_paste: bool,
        elevated: bool,
    }

    impl Keyboard for Fake {
        fn send_text(&self, text: &str) -> Result<bool, String> {
            if self.typing_fails {
                return Err("XTEST refused".into());
            }
            self.log.lock().unwrap().push(format!("type:{text}"));
            Ok(true)
        }

        fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
            let held = self.clipboard.lock().unwrap().0.clone().unwrap_or_default();
            self.log
                .lock()
                .unwrap()
                .push(format!("chord:{}:{held}", keys.len()));
            if self.foreign_copy_on_paste {
                let mut clip = self.clipboard.lock().unwrap();
                clip.0 = Some("someone else's".into());
                clip.1 += 1;
            }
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
            clip.0 = Some(text.to_string());
            clip.1 += 1;
            self.log.lock().unwrap().push(format!("set:{text}:{exclude}"));
            Ok(())
        }

        fn sequence_number(&self) -> u64 {
            self.clipboard.lock().unwrap().1
        }
    }

    impl FocusedApp for Fake {
        fn name(&self) -> String {
            "unknown".into()
        }

        fn permission_granted(&self) -> bool {
            true
        }

        fn injection_blocked(&self) -> Option<String> {
            self.elevated
                .then(|| "focused window is elevated (admin)".to_string())
        }
    }

    fn injector(fake: &Arc<Fake>, tier: Tier, paste: Option<Paste>, overrides: Vec<AppOverride>) -> Injector {
        let capabilities = capabilities_for(tier, true, paste);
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

    fn no_settle(process: &str, strategy: &str) -> AppOverride {
        AppOverride {
            settle_delay_ms: 0,
            ..AppOverride::new(process, strategy)
        }
    }

    #[test]
    fn x11_types() {
        let fake = Arc::new(Fake::default());
        let result = injector(&fake, Tier::Whole, None, vec![]).insert("hello", "kate");
        assert_eq!(result.outcome, Outcome::Inserted);
        assert_eq!(*fake.log.lock().unwrap(), vec!["type:hello"]);
    }

    #[test]
    fn x11_falls_through_to_paste_when_typing_fails() {
        let fake = Arc::new(Fake {
            typing_fails: true,
            ..Fake::default()
        });
        let result =
            injector(&fake, Tier::Whole, None, vec![no_settle("kate", "type")]).insert("hello", "kate");
        assert_eq!(result.outcome, Outcome::Fallback);
        assert!(result.typing_failed);
        assert_eq!(*fake.log.lock().unwrap(), vec!["set:hello:true", "chord:2:hello"]);
    }

    #[test]
    fn wayland_pastes_and_restores_what_was_there() {
        let fake = Arc::new(Fake::default());
        fake.clipboard.lock().unwrap().0 = Some("mine".into());
        let inj = injector(
            &fake,
            Tier::Portal,
            Some(Paste::DataControl),
            vec![no_settle("unknown", "clipboard")],
        );
        assert_eq!(inj.insert("hello", "unknown").outcome, Outcome::Inserted);
        assert_eq!(
            *fake.log.lock().unwrap(),
            vec!["set:hello:true", "chord:2:hello", "set:mine:false"]
        );
    }

    #[test]
    fn a_copy_by_someone_else_is_not_overwritten() {
        let fake = Arc::new(Fake {
            foreign_copy_on_paste: true,
            ..Fake::default()
        });
        fake.clipboard.lock().unwrap().0 = Some("mine".into());
        let inj = injector(
            &fake,
            Tier::Portal,
            Some(Paste::DataControl),
            vec![no_settle("unknown", "clipboard")],
        );
        inj.insert("hello", "unknown");
        assert_eq!(fake.get_text().as_deref(), Some("someone else's"));
    }

    #[test]
    fn wayland_typing_never_falls_through_to_paste() {
        let fake = Arc::new(Fake {
            typing_fails: true,
            ..Fake::default()
        });
        let inj = injector(
            &fake,
            Tier::Portal,
            Some(Paste::DataControl),
            vec![no_settle("unknown", "type")],
        );
        let result = inj.insert("hello", "unknown");
        assert_eq!(result.outcome, Outcome::Failed);
        assert!(result.on_clipboard);
        assert_eq!(*fake.log.lock().unwrap(), vec!["set:hello:false"]);
    }

    #[test]
    fn with_no_paste_mechanism_the_wayland_tiers_type() {
        let fake = Arc::new(Fake::default());
        let result = injector(&fake, Tier::Reduced, None, vec![]).insert("hello", "unknown");
        assert_eq!(result.outcome, Outcome::Inserted);
        assert_eq!(*fake.log.lock().unwrap(), vec!["type:hello"]);
    }

    #[test]
    fn notify_only_touches_nothing() {
        let fake = Arc::new(Fake::default());
        let inj = injector(
            &fake,
            Tier::Whole,
            None,
            vec![AppOverride::new("KeePassXC", "notify-only")],
        );
        assert_eq!(inj.insert("hello", "keepassxc").outcome, Outcome::NotifyOnly);
        assert!(fake.log.lock().unwrap().is_empty());
    }

    #[test]
    fn a_window_that_would_drop_the_input_is_left_alone() {
        let fake = Arc::new(Fake {
            elevated: true,
            ..Fake::default()
        });
        let result = injector(&fake, Tier::Whole, None, vec![]).insert("hello", "taskmgr.exe");
        assert_eq!(result.outcome, Outcome::NotifyOnly);
        assert_eq!(result.detail, "focused window is elevated (admin)");
        assert!(fake.log.lock().unwrap().is_empty());
    }

    #[test]
    fn typing_is_chunked_by_utf16_unit_and_never_through_a_surrogate_pair() {
        assert_eq!(utf16_chunks("abcdef", 4), vec!["abcd", "ef"]);
        assert_eq!(utf16_chunks("ab😀cd", 3), vec!["ab", "😀c", "d"]);
        assert_eq!(utf16_chunks("😀😀", 1), vec!["😀", "😀"]);
        assert_eq!(utf16_chunks("日本語", 2), vec!["日本", "語"]);
        assert!(utf16_chunks("", 4).is_empty());
        let fake = Arc::new(Fake::default());
        let chunked = AppOverride {
            chunk_size: 3,
            ..no_settle("kate", "type")
        };
        injector(&fake, Tier::Whole, None, vec![chunked]).insert("ab😀cd", "kate");
        assert_eq!(*fake.log.lock().unwrap(), vec!["type:ab", "type:😀c", "type:d"]);
    }

    #[test]
    fn an_app_is_learned_once_and_never_over_a_rule_that_names_it() {
        let learned = learn_override("Slack.exe", &[]).unwrap();
        assert_eq!(
            (
                learned.process.as_str(),
                learned.strategy.as_str(),
                learned.learned
            ),
            ("slack.exe", "clipboard", true)
        );
        assert_eq!(learn_override("unknown", &[]), None);
        assert_eq!(learn_override("", &[]), None);
        assert_eq!(
            learn_override("slack.exe", &[AppOverride::new("SLACK.EXE", "type")]),
            None
        );
        assert_eq!(learn_override("slack.exe", &[learned]), None);
    }

    #[test]
    fn an_override_names_its_own_paste_chord() {
        let fake = Arc::new(Fake::default());
        let konsole = AppOverride {
            paste_chord: "ctrl+shift+v".into(),
            ..no_settle("org.kde.konsole", "clipboard")
        };
        injector(&fake, Tier::Whole, None, vec![konsole]).insert("ls", "org.kde.konsole");
        assert_eq!(fake.log.lock().unwrap()[1], "chord:3:ls");
    }
}
