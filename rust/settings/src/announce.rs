//! What a window says aloud to a screen reader, beyond what it shows.
//!
//! Today's windows raise an alert at eight moments: a wizard page turning, a
//! setting whose change restarts something, a download starting, ending or
//! being stopped, an undo being offered, a chord that cannot be recorded, an
//! app that already has a rule, and a permission arriving. Here each window
//! names the texts that are worth saying (`alerts`), and this module says the
//! ones that are new. The words go out on one text in the window that is a
//! live region; the platform's accessibility API announces a live region's
//! text when it changes, to whoever is listening, and costs nothing when
//! nobody is.

use cadent::config::Config;

pub const DOWNLOADING: &str = "Downloading the speech model.";

/// The texts a window would say, each under a name that stays the same from
/// one look to the next.
pub type Alerts = Vec<(&'static str, String)>;

#[derive(Default)]
pub struct Announcer {
    /// What was there at the last look. `None` before the first: a window
    /// that has just opened is read by the screen reader as it is, and
    /// saying its texts as well would say them twice.
    heard: Option<Alerts>,
    last: String,
}

/// Marks a text that is said twice running, so that it changes and is said
/// again. It has no width and no sound.
const AGAIN: char = '\u{200B}';

impl Announcer {
    /// Take a look at the window's alerts, with anything `extra` that
    /// happened since the last look. Returns what to say now, or nothing.
    pub fn hear(&mut self, alerts: Alerts, extra: Option<String>) -> Option<String> {
        let before = self.heard.replace(alerts.clone());
        let mut fresh: Vec<String> = extra.into_iter().collect();
        if let Some(before) = before {
            fresh.extend(alerts.into_iter().filter_map(|(name, text)| {
                let was = before
                    .iter()
                    .find(|(other, _)| *other == name)
                    .map(|(_, text)| text);
                (!text.is_empty() && was != Some(&text)).then_some(text)
            }));
        }
        if fresh.is_empty() {
            return None;
        }
        let mut words = fresh.join(" ");
        if words == self.last {
            words.push(AGAIN);
        }
        self.last = words.clone();
        Some(words)
    }
}

/// The alert for a change that restarts part of Cadent, in today's words, or
/// nothing for a change that simply applies.
pub fn restart(before: &Config, after: &Config) -> Option<String> {
    let restarted =
        cadent::config::differences(before, after)
            .into_iter()
            .find_map(|(field, _)| match field.as_str() {
                "stt_engine" | "stt_model" | "stt_device" => Some("the speech engine"),
                "input_device" => Some("microphone capture"),
                "hotkey" | "hotkey_mode" | "cleanup_hotkey" | "min_hold_ms" => Some("the hotkey listener"),
                "llm_model_path" | "llm_max_tokens" | "llm_runtime" => Some("the cleanup model"),
                _ => None,
            })?;
    Some(format!("Setting changed — restarting {restarted}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alerts(pairs: &[(&'static str, &str)]) -> Alerts {
        pairs
            .iter()
            .map(|(name, text)| (*name, text.to_string()))
            .collect()
    }

    #[test]
    fn a_window_that_has_just_opened_says_nothing() {
        let mut announcer = Announcer::default();
        assert_eq!(announcer.hear(alerts(&[("undo", "Removed “x”.")]), None), None);
        assert_eq!(announcer.hear(alerts(&[("undo", "Removed “x”.")]), None), None);
    }

    #[test]
    fn a_text_is_said_when_it_appears_or_changes_and_not_when_it_goes() {
        let mut announcer = Announcer::default();
        announcer.hear(alerts(&[("undo", ""), ("problem", "")]), None);
        assert_eq!(
            announcer.hear(alerts(&[("undo", "Removed “x”."), ("problem", "")]), None),
            Some("Removed “x”.".into())
        );
        assert_eq!(
            announcer.hear(alerts(&[("undo", "Removed “x”."), ("problem", "")]), None),
            None
        );
        assert_eq!(
            announcer.hear(
                alerts(&[("undo", "Removed “y”."), ("problem", "Hold one key.")]),
                None
            ),
            Some("Removed “y”. Hold one key.".into())
        );
        assert_eq!(
            announcer.hear(alerts(&[("undo", ""), ("problem", "")]), None),
            None
        );
    }

    #[test]
    fn the_same_words_twice_running_are_still_a_change() {
        let mut announcer = Announcer::default();
        announcer.hear(alerts(&[("problem", "")]), None);
        let first = announcer
            .hear(alerts(&[("problem", "Hold one key.")]), None)
            .unwrap();
        announcer.hear(alerts(&[("problem", "")]), None);
        let second = announcer
            .hear(alerts(&[("problem", "Hold one key.")]), None)
            .unwrap();
        assert_ne!(first, second);
        assert_eq!(second.trim_end_matches(AGAIN), first);
    }

    #[test]
    fn something_that_happened_is_said_even_at_the_first_look() {
        let mut announcer = Announcer::default();
        assert_eq!(
            announcer.hear(
                Vec::new(),
                Some("Setting changed — restarting the speech engine.".into())
            ),
            Some("Setting changed — restarting the speech engine.".into())
        );
    }

    #[test]
    fn only_a_change_that_restarts_something_is_announced_in_todays_words() {
        let before = Config::default();
        let with = |change: &dyn Fn(&mut Config)| {
            let mut after = before.clone();
            change(&mut after);
            restart(&before, &after)
        };
        assert_eq!(with(&|_| {}), None);
        assert_eq!(with(&|c| c.theme = "dark".into()), None);
        assert_eq!(with(&|c| c.cleanup_mode = true), None);
        assert_eq!(
            with(&|c| c.stt_model = "parakeet-tdt-0.6b-v3".into()).as_deref(),
            Some("Setting changed — restarting the speech engine.")
        );
        assert_eq!(
            with(&|c| c.input_device = Some("USB".into())).as_deref(),
            Some("Setting changed — restarting microphone capture.")
        );
        assert_eq!(
            with(&|c| c.min_hold_ms = 300).as_deref(),
            Some("Setting changed — restarting the hotkey listener.")
        );
        assert_eq!(
            with(&|c| c.llm_runtime = "cpu".into()).as_deref(),
            Some("Setting changed — restarting the cleanup model.")
        );
    }
}
