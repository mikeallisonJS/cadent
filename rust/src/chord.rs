//! The push-to-talk chord state machine: `cadent/chord.py`, ported as a table.
//!
//! Pure logic with no OS hook. A tap feeds it `(keysym, down, injected, now)`
//! and performs the actions it returns.

use crate::keys::{parse_combo, Group};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Discard,
    MaskMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Hold,
    Toggle,
    TapOrHold,
}

impl Mode {
    pub fn parse(name: &str) -> Mode {
        match name {
            "hold" => Mode::Hold,
            "toggle" => Mode::Toggle,
            _ => Mode::TapOrHold,
        }
    }
}

#[derive(Default)]
struct ModeState {
    active: bool,
    on: bool,
    armed: bool,
    pressing: bool,
    latched: bool,
    press_started_recording: bool,
    start_t: f64,
}

pub struct ChordStateMachine {
    mode: Mode,
    min_hold_s: f64,
    groups: Vec<Group>,
    chord_keys: HashSet<u32>,
    down: HashSet<u32>,
    state: ModeState,
}

impl ChordStateMachine {
    pub fn new(combo: &str, mode: Mode, min_hold_s: f64) -> Result<Self, String> {
        let groups = parse_combo(combo)?;
        let chord_keys = groups.iter().flatten().copied().collect();
        Ok(ChordStateMachine {
            mode,
            min_hold_s,
            groups,
            chord_keys,
            down: HashSet::new(),
            state: ModeState {
                armed: true,
                ..ModeState::default()
            },
        })
    }

    fn satisfied(&self) -> bool {
        self.groups
            .iter()
            .all(|g| g.iter().any(|k| self.down.contains(k)))
    }

    pub fn on_event(&mut self, key: u32, is_down: bool, injected: bool, now: f64) -> Vec<Action> {
        if injected {
            return Vec::new();
        }
        if is_down {
            self.on_down(key, now)
        } else {
            self.on_up(key, now)
        }
    }

    fn on_down(&mut self, key: u32, now: f64) -> Vec<Action> {
        if !self.down.insert(key) {
            return Vec::new();
        }
        if !self.chord_keys.contains(&key) {
            return self.other_key_down();
        }
        if !self.satisfied() {
            return Vec::new();
        }
        self.chord_down(now)
    }

    fn on_up(&mut self, key: u32, now: f64) -> Vec<Action> {
        self.down.remove(&key);
        let chord_broken = self.chord_keys.contains(&key) && !self.satisfied();
        let chord_released = !self.chord_keys.iter().any(|k| self.down.contains(k));
        self.key_up(chord_broken, chord_released, now)
    }

    fn other_key_down(&mut self) -> Vec<Action> {
        let s = &mut self.state;
        match self.mode {
            Mode::Hold if s.active => {
                s.active = false;
                vec![Action::Discard]
            }
            Mode::TapOrHold if s.pressing && s.press_started_recording => {
                s.pressing = false;
                s.latched = false;
                vec![Action::Discard]
            }
            _ => Vec::new(),
        }
    }

    fn chord_down(&mut self, now: f64) -> Vec<Action> {
        let s = &mut self.state;
        match self.mode {
            Mode::Hold => {
                if s.active {
                    return Vec::new();
                }
                s.active = true;
                s.start_t = now;
                vec![Action::MaskMenu, Action::Start]
            }
            Mode::Toggle => {
                if !s.armed {
                    return Vec::new();
                }
                s.armed = false;
                s.on = !s.on;
                vec![Action::MaskMenu, if s.on { Action::Start } else { Action::Stop }]
            }
            Mode::TapOrHold => {
                if !s.armed {
                    return Vec::new();
                }
                s.armed = false;
                s.pressing = true;
                s.start_t = now;
                s.press_started_recording = !s.latched;
                if s.latched {
                    return vec![Action::MaskMenu];
                }
                s.latched = true;
                vec![Action::MaskMenu, Action::Start]
            }
        }
    }

    fn key_up(&mut self, chord_broken: bool, chord_released: bool, now: f64) -> Vec<Action> {
        let s = &mut self.state;
        match self.mode {
            Mode::Hold => {
                if !(s.active && chord_broken) {
                    return Vec::new();
                }
                s.active = false;
                let held = now - s.start_t;
                vec![if held < self.min_hold_s {
                    Action::Discard
                } else {
                    Action::Stop
                }]
            }
            Mode::Toggle => {
                if chord_released {
                    s.armed = true;
                }
                Vec::new()
            }
            Mode::TapOrHold => {
                let mut actions = Vec::new();
                if s.pressing && chord_broken {
                    s.pressing = false;
                    let held = now - s.start_t;
                    if !s.press_started_recording || held >= self.min_hold_s {
                        s.latched = false;
                        actions.push(Action::Stop);
                    }
                }
                if chord_released {
                    s.armed = true;
                }
                actions
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Action::*;
    use super::*;
    use crate::keys::{XK_CONTROL_L as CTRL, XK_CONTROL_R as RCTRL, XK_SUPER_L as WIN};

    const A: u32 = 'a' as u32;

    type Case = (&'static str, Mode, &'static [(u32, bool, f64)], &'static [Action]);

    fn run(mode: Mode, events: &[(u32, bool, f64)]) -> Vec<Action> {
        let mut sm = ChordStateMachine::new("<ctrl>+<cmd>", mode, 0.2).unwrap();
        events
            .iter()
            .flat_map(|&(k, d, t)| sm.on_event(k, d, false, t))
            .collect()
    }

    #[test]
    fn the_table() {
        let cases: &[Case] = &[
            (
                "hold: a long hold starts and stops",
                Mode::Hold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, false, 1.0),
                    (CTRL, false, 1.0),
                ],
                &[MaskMenu, Start, Stop],
            ),
            (
                "hold: a release under min-hold discards",
                Mode::Hold,
                &[(CTRL, true, 0.0), (WIN, true, 0.0), (WIN, false, 0.1)],
                &[MaskMenu, Start, Discard],
            ),
            (
                "hold: another key mid-hold cancels",
                Mode::Hold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (A, true, 0.5),
                    (WIN, false, 1.0),
                ],
                &[MaskMenu, Start, Discard],
            ),
            (
                "hold: auto-repeat keydowns are idempotent",
                Mode::Hold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, true, 0.3),
                    (CTRL, true, 0.4),
                    (CTRL, false, 1.0),
                ],
                &[MaskMenu, Start, Stop],
            ),
            (
                "hold: either side of a bare modifier satisfies it",
                Mode::Hold,
                &[(RCTRL, true, 0.0), (WIN, true, 0.0), (RCTRL, false, 1.0)],
                &[MaskMenu, Start, Stop],
            ),
            (
                "toggle: flips on chord-down, re-arms on full release",
                Mode::Toggle,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, false, 0.1),
                    (WIN, true, 0.2),
                    (WIN, false, 0.3),
                    (CTRL, false, 0.3),
                    (CTRL, true, 1.0),
                    (WIN, true, 1.0),
                ],
                &[MaskMenu, Start, MaskMenu, Stop],
            ),
            (
                "tap-or-hold: a hold stops on release",
                Mode::TapOrHold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, false, 1.0),
                    (CTRL, false, 1.0),
                ],
                &[MaskMenu, Start, Stop],
            ),
            (
                "tap-or-hold: a tap latches, the next press stops on release",
                Mode::TapOrHold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, false, 0.1),
                    (CTRL, false, 0.1),
                    (CTRL, true, 2.0),
                    (WIN, true, 2.0),
                    (WIN, false, 2.05),
                    (CTRL, false, 2.05),
                ],
                &[MaskMenu, Start, MaskMenu, Stop],
            ),
            (
                "tap-or-hold: another key during the starting press discards",
                Mode::TapOrHold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (A, true, 0.5),
                    (WIN, false, 1.0),
                ],
                &[MaskMenu, Start, Discard],
            ),
            (
                "tap-or-hold: another key while latched does not discard",
                Mode::TapOrHold,
                &[
                    (CTRL, true, 0.0),
                    (WIN, true, 0.0),
                    (WIN, false, 0.1),
                    (CTRL, false, 0.1),
                    (A, true, 0.5),
                    (A, false, 0.6),
                ],
                &[MaskMenu, Start],
            ),
        ];
        for (name, mode, events, expected) in cases {
            assert_eq!(&run(*mode, events), expected, "{name}");
        }
    }

    #[test]
    fn injected_events_never_reach_the_machine() {
        let mut sm = ChordStateMachine::new("<ctrl>+<cmd>", Mode::Hold, 0.2).unwrap();
        assert!(sm.on_event(CTRL, true, true, 0.0).is_empty());
        assert!(sm.on_event(WIN, true, true, 0.0).is_empty());
        assert_eq!(sm.on_event(CTRL, true, false, 0.0), vec![]);
    }
}
