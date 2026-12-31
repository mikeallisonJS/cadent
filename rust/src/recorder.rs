//! Turning the keys a person presses into a stored chord: `ChordRecorder` in
//! `cadent/chord.py`, ported. It is `keys::parse_combo` the other way round.
//!
//! Feed it the hotkey tap's own events. It answers on the release that leaves
//! nothing held, with what those keys spell or why they cannot be a chord.
//! Press order does not matter: modifiers are written in the table's order
//! with the key last. A key that was down before recording began and comes up
//! during it is nobody's business.

use crate::keys::{
    XK_ALT_L, XK_ALT_R, XK_CONTROL_L, XK_CONTROL_R, XK_F1, XK_SHIFT_L, XK_SHIFT_R, XK_SUPER_L, XK_SUPER_R,
};
use std::collections::HashSet;

pub const UNKNOWN_KEY: &str =
    "That key can't be part of a hotkey — use modifier keys with a letter, digit or function key.";
pub const TWO_KEYS: &str = "Hold one key with the modifiers, not two.";
pub const LONE_KEY: &str =
    "A letter or digit alone would fire while you type — hold a modifier with it, or use a function key.";

const SIDES: [(&str, u32, u32); 4] = [
    ("ctrl", XK_CONTROL_L, XK_CONTROL_R),
    ("shift", XK_SHIFT_L, XK_SHIFT_R),
    ("alt", XK_ALT_L, XK_ALT_R),
    ("cmd", XK_SUPER_L, XK_SUPER_R),
];

/// The chord part a key writes, or `None` for a key no chord can name.
pub fn part_for(keysym: u32, sided: bool) -> Option<String> {
    for (name, left, right) in SIDES {
        if keysym == left || keysym == right {
            return Some(match (sided, keysym == left) {
                (false, _) => format!("<{name}>"),
                (true, true) => format!("<l{name}>"),
                (true, false) => format!("<r{name}>"),
            });
        }
    }
    if (XK_F1..XK_F1 + 24).contains(&keysym) {
        return Some(format!("f{}", keysym - XK_F1 + 1));
    }
    match char::from_u32(keysym) {
        Some(' ') => Some("space".into()),
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => Some(c.to_string()),
        _ => None,
    }
}

fn modifier_rank(part: &str) -> Option<usize> {
    let name = part.strip_prefix('<')?.strip_suffix('>')?;
    SIDES
        .iter()
        .position(|(base, _, _)| name == *base || name == format!("l{base}") || name == format!("r{base}"))
}

fn is_function_key(part: &str) -> bool {
    part.strip_prefix('f').is_some_and(|n| n.parse::<u32>().is_ok())
}

#[derive(Debug, Default)]
pub struct Recorder {
    sided: bool,
    down: HashSet<u32>,
    pressed: Vec<(u32, Option<String>)>,
}

impl Recorder {
    pub fn new(sided: bool) -> Recorder {
        Recorder {
            sided,
            ..Recorder::default()
        }
    }

    /// `Some` once the last key is let go: the chord, or the problem with it.
    pub fn on_event(&mut self, keysym: u32, is_down: bool) -> Option<Result<String, &'static str>> {
        if is_down {
            self.down.insert(keysym);
            if !self.pressed.iter().any(|(key, _)| *key == keysym) {
                self.pressed.push((keysym, part_for(keysym, self.sided)));
            }
            return None;
        }
        self.down.remove(&keysym);
        if !self.down.is_empty() || self.pressed.is_empty() {
            return None;
        }
        let mut parts: Vec<Option<String>> = Vec::new();
        for (_, part) in std::mem::take(&mut self.pressed) {
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        Some(spell(parts))
    }
}

fn spell(parts: Vec<Option<String>>) -> Result<String, &'static str> {
    let parts: Vec<String> = parts.into_iter().collect::<Option<_>>().ok_or(UNKNOWN_KEY)?;
    let mut modifiers: Vec<(usize, &String)> = parts
        .iter()
        .filter_map(|part| modifier_rank(part).map(|rank| (rank, part)))
        .collect();
    modifiers.sort();
    let keys: Vec<&String> = parts
        .iter()
        .filter(|part| modifier_rank(part).is_none())
        .collect();
    if keys.len() > 1 {
        return Err(TWO_KEYS);
    }
    if modifiers.is_empty() && !keys.first().is_some_and(|key| is_function_key(key)) {
        return Err(LONE_KEY);
    }
    Ok(modifiers
        .into_iter()
        .map(|(_, part)| part)
        .chain(keys)
        .cloned()
        .collect::<Vec<_>>()
        .join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse_combo;

    fn record(sided: bool, events: &[(u32, bool)]) -> Option<Result<String, &'static str>> {
        let mut recorder = Recorder::new(sided);
        let mut answer = None;
        for (key, down) in events {
            answer = recorder.on_event(*key, *down);
        }
        answer
    }

    #[test]
    fn modifiers_are_written_in_the_tables_order_whatever_order_they_were_pressed_in() {
        let answer = record(
            false,
            &[
                (XK_ALT_L, true),
                (XK_CONTROL_L, true),
                (XK_ALT_L, false),
                (XK_CONTROL_L, false),
            ],
        );
        assert_eq!(answer, Some(Ok("<ctrl>+<alt>".into())));
    }

    #[test]
    fn it_answers_only_when_the_last_key_comes_up() {
        let mut recorder = Recorder::new(false);
        assert_eq!(recorder.on_event(XK_CONTROL_L, true), None);
        assert_eq!(recorder.on_event(XK_SUPER_L, true), None);
        assert_eq!(recorder.on_event(XK_CONTROL_L, false), None);
        assert_eq!(
            recorder.on_event(XK_SUPER_L, false),
            Some(Ok("<ctrl>+<cmd>".into()))
        );
    }

    #[test]
    fn both_of_a_pair_are_one_modifier_unless_sides_are_kept() {
        let both = [
            (XK_CONTROL_L, true),
            (XK_CONTROL_R, true),
            (XK_CONTROL_L, false),
            (XK_CONTROL_R, false),
        ];
        assert_eq!(record(false, &both), Some(Ok("<ctrl>".into())));
        let right = [
            (XK_CONTROL_R, true),
            (XK_SUPER_L, true),
            (XK_SUPER_L, false),
            (XK_CONTROL_R, false),
        ];
        assert_eq!(record(true, &right), Some(Ok("<rctrl>+<lcmd>".into())));
    }

    #[test]
    fn a_key_goes_last_and_a_function_key_may_stand_alone() {
        let chord = [
            ('k' as u32, true),
            (XK_SHIFT_L, true),
            (XK_CONTROL_L, true),
            ('k' as u32, false),
            (XK_SHIFT_L, false),
            (XK_CONTROL_L, false),
        ];
        assert_eq!(record(false, &chord), Some(Ok("<ctrl>+<shift>+k".into())));
        assert_eq!(
            record(false, &[(XK_F1 + 8, true), (XK_F1 + 8, false)]),
            Some(Ok("f9".into()))
        );
        assert_eq!(
            record(
                false,
                &[
                    (XK_CONTROL_L, true),
                    (0x20, true),
                    (0x20, false),
                    (XK_CONTROL_L, false)
                ]
            ),
            Some(Ok("<ctrl>+space".into()))
        );
    }

    #[test]
    fn what_cannot_be_a_chord_says_why() {
        assert_eq!(
            record(false, &[('a' as u32, true), ('a' as u32, false)]),
            Some(Err(LONE_KEY))
        );
        let two = [
            (XK_CONTROL_L, true),
            ('a' as u32, true),
            ('b' as u32, true),
            ('a' as u32, false),
            ('b' as u32, false),
            (XK_CONTROL_L, false),
        ];
        assert_eq!(record(false, &two), Some(Err(TWO_KEYS)));
        let unknown = [
            (XK_CONTROL_L, true),
            (0xFF1B, true),
            (0xFF1B, false),
            (XK_CONTROL_L, false),
        ];
        assert_eq!(record(false, &unknown), Some(Err(UNKNOWN_KEY)));
    }

    #[test]
    fn a_key_held_before_recording_began_is_ignored() {
        let mut recorder = Recorder::new(false);
        assert_eq!(recorder.on_event(XK_SHIFT_L, false), None);
        assert_eq!(recorder.on_event(XK_F1, true), None);
        assert_eq!(recorder.on_event(XK_F1, false), Some(Ok("f1".into())));
    }

    #[test]
    fn everything_it_writes_the_chord_grammar_reads_back() {
        for sided in [false, true] {
            for (_, left, right) in SIDES {
                for key in [left, right] {
                    let chord = record(
                        sided,
                        &[(key, true), ('d' as u32, true), ('d' as u32, false), (key, false)],
                    )
                    .unwrap()
                    .unwrap();
                    let groups = parse_combo(&chord).unwrap();
                    assert!(groups[0].contains(&key), "{chord}");
                    assert_eq!(groups[0].len(), if sided { 1 } else { 2 }, "{chord}");
                }
            }
        }
    }
}
