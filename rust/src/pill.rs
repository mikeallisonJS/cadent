//! What the overlay shows, as pure logic: the seven states, the hide toggle
//! and the minimum time on screen. `cadent/pill.py`, ported. A platform's
//! pill draws whatever frame this hands it.
//!
//! Shape carries the mode and colour carries the state. The leading glyph is
//! the mode, so the pill says which mode is on before anyone speaks. The pill
//! also carries the terse failure, because Windows' Do Not Disturb hides tray
//! toasts and nothing hides Cadent's own window.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Hidden,
    Recording,
    Transcribing,
    Cleaning,
    Cancelled,
    Paused,
    Failure,
}

impl State {
    /// Everything but a failure is activity, and the hide toggle hides it.
    fn is_activity(self) -> bool {
        !matches!(self, State::Hidden | State::Failure)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Mic,
    Cleanup,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelStyle {
    Plain,
    Muted,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meter {
    Voice,
    Indeterminate,
}

/// Everything a renderer needs for one state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub state: State,
    pub glyph: Option<Glyph>,
    pub label: String,
    pub label_style: LabelStyle,
    pub meter: Option<Meter>,
    pub timeout: Option<Duration>,
}

impl Frame {
    pub fn hidden() -> Frame {
        Frame {
            state: State::Hidden,
            glyph: None,
            label: String::new(),
            label_style: LabelStyle::Plain,
            meter: None,
            timeout: None,
        }
    }

    pub fn visible(&self) -> bool {
        self.state != State::Hidden
    }
}

pub const TRANSIENT: Duration = Duration::from_millis(1000);
pub const PAUSED: Duration = Duration::from_millis(1500);
pub const FAILURE: Duration = Duration::from_millis(2500);
pub const MIN_VISIBLE: Duration = Duration::from_millis(400);

/// The one place a state turns into glyph, label, meter and timeout.
pub fn frame(state: State, cleanup: bool, detail: &str) -> Frame {
    let mode = if cleanup { Glyph::Cleanup } else { Glyph::Mic };
    let (glyph, label, label_style, meter, timeout) = match state {
        State::Hidden => return Frame::hidden(),
        State::Recording => (Some(mode), "", LabelStyle::Plain, Some(Meter::Voice), None),
        State::Transcribing => (
            Some(mode),
            "",
            LabelStyle::Plain,
            Some(Meter::Indeterminate),
            None,
        ),
        State::Cleaning => (
            Some(Glyph::Cleanup),
            "Cleaning up",
            LabelStyle::Muted,
            Some(Meter::Indeterminate),
            None,
        ),
        State::Cancelled => (None, "Cancelled", LabelStyle::Muted, None, Some(TRANSIENT)),
        State::Paused => (None, "Paused", LabelStyle::Muted, None, Some(PAUSED)),
        State::Failure => (
            Some(Glyph::Warning),
            if detail.is_empty() {
                "Dictation failed"
            } else {
                detail
            },
            LabelStyle::Danger,
            None,
            Some(FAILURE),
        ),
    };
    Frame {
        state,
        glyph,
        label: label.to_string(),
        label_style,
        meter,
        timeout,
    }
}

const METER_FLOOR_DB: f32 = -60.0;
const METER_CEIL_DB: f32 = -6.0;

/// An RMS level as 0 to 1, logarithmically, the way hearing works.
pub fn meter_scale(rms: f32) -> f32 {
    if rms <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * rms.log10();
    ((db - METER_FLOOR_DB) / (METER_CEIL_DB - METER_FLOOR_DB)).clamp(0.0, 1.0)
}

/// Whether a requested state is shown, and when the pill may leave. It holds
/// the two rules that need memory: the hide toggle, and the minimum time on
/// screen. A two-word dictation on a GPU can go from recording to hidden in
/// under 200 ms; the floor stops it strobing.
pub struct Policy {
    pub show_activity: bool,
    shown_at: Option<Instant>,
    pub state: State,
}

impl Policy {
    pub fn new(show_activity: bool) -> Policy {
        Policy {
            show_activity,
            shown_at: None,
            state: State::Hidden,
        }
    }

    /// The frame to draw, and how long to wait before drawing it. The wait is
    /// only ever on the way out, when the pill has not yet been up long
    /// enough to read.
    pub fn request(&mut self, state: State, cleanup: bool, detail: &str, now: Instant) -> (Frame, Duration) {
        let state = if state.is_activity() && !self.show_activity {
            State::Hidden
        } else {
            state
        };
        let target = frame(state, cleanup, detail);
        if target.state == State::Hidden {
            let wait = self
                .shown_at
                .map(|shown| MIN_VISIBLE.saturating_sub(now.saturating_duration_since(shown)))
                .unwrap_or_default();
            self.state = State::Hidden;
            self.shown_at = None;
            return (target, wait);
        }
        self.shown_at.get_or_insert(now);
        self.state = target.state;
        (target, Duration::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seven_states() {
        let cases = [
            (
                State::Recording,
                false,
                Some(Glyph::Mic),
                "",
                Some(Meter::Voice),
                None,
            ),
            (
                State::Recording,
                true,
                Some(Glyph::Cleanup),
                "",
                Some(Meter::Voice),
                None,
            ),
            (
                State::Transcribing,
                false,
                Some(Glyph::Mic),
                "",
                Some(Meter::Indeterminate),
                None,
            ),
            (
                State::Transcribing,
                true,
                Some(Glyph::Cleanup),
                "",
                Some(Meter::Indeterminate),
                None,
            ),
            (
                State::Cleaning,
                false,
                Some(Glyph::Cleanup),
                "Cleaning up",
                Some(Meter::Indeterminate),
                None,
            ),
            (State::Cancelled, true, None, "Cancelled", None, Some(TRANSIENT)),
            (State::Paused, false, None, "Paused", None, Some(PAUSED)),
            (
                State::Failure,
                false,
                Some(Glyph::Warning),
                "Dictation failed",
                None,
                Some(FAILURE),
            ),
            (State::Hidden, true, None, "", None, None),
        ];
        for (state, cleanup, glyph, label, meter, timeout) in cases {
            let got = frame(state, cleanup, "");
            assert_eq!(
                (got.glyph, got.label.as_str(), got.meter, got.timeout),
                (glyph, label, meter, timeout),
                "{state:?}"
            );
            assert_eq!(got.visible(), state != State::Hidden);
        }
        let failure = frame(State::Failure, true, "Not inserted");
        assert_eq!(
            (failure.label.as_str(), failure.label_style),
            ("Not inserted", LabelStyle::Danger)
        );
        assert_eq!(frame(State::Cancelled, false, "").label_style, LabelStyle::Muted);
        assert_eq!(frame(State::Paused, false, "").label_style, LabelStyle::Muted);
    }

    #[test]
    fn the_toggle_hides_activity_and_never_a_failure() {
        let now = Instant::now();
        for state in [
            State::Recording,
            State::Transcribing,
            State::Cleaning,
            State::Cancelled,
            State::Paused,
        ] {
            let mut policy = Policy::new(false);
            let (shown, wait) = policy.request(state, false, "", now);
            assert_eq!((shown.state, wait), (State::Hidden, Duration::ZERO), "{state:?}");
            assert_eq!(policy.request(State::Hidden, false, "", now).1, Duration::ZERO);
        }
        let mut policy = Policy::new(false);
        assert_eq!(
            policy.request(State::Failure, false, "x", now).0.state,
            State::Failure
        );
        let mut on = Policy::new(true);
        assert_eq!(
            on.request(State::Recording, false, "", now).0.state,
            State::Recording
        );
        assert_eq!(on.state, State::Recording);
    }

    #[test]
    fn a_hide_waits_out_the_floor_measured_from_the_first_show() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut policy = Policy::new(true);
        policy.request(State::Recording, false, "", at(0));
        assert_eq!(
            policy.request(State::Hidden, false, "", at(100)).1,
            Duration::from_millis(300)
        );
        assert_eq!(
            policy.request(State::Hidden, false, "", at(120)).1,
            Duration::ZERO
        );

        policy.request(State::Recording, false, "", at(1000));
        policy.request(State::Transcribing, false, "", at(1300));
        assert_eq!(
            policy.request(State::Hidden, false, "", at(1350)).1,
            Duration::from_millis(50)
        );

        policy.request(State::Recording, false, "", at(2000));
        assert_eq!(
            policy.request(State::Hidden, false, "", at(2600)).1,
            Duration::ZERO
        );
        assert_eq!(policy.state, State::Hidden);
    }

    #[test]
    fn the_meter_is_logarithmic_monotonic_and_clamped() {
        assert_eq!(meter_scale(0.0), 0.0);
        assert_eq!(meter_scale(-1.0), 0.0);
        assert_eq!(meter_scale(0.000_1), 0.0);
        assert_eq!(meter_scale(1.0), 1.0);
        let conversational = meter_scale(0.05);
        assert!((0.4..0.9).contains(&conversational), "{conversational}");
        assert!(meter_scale(0.005) > 0.2);
        let levels = [0.001, 0.003, 0.01, 0.03, 0.1, 0.3];
        assert!(levels.windows(2).all(|w| meter_scale(w[0]) < meter_scale(w[1])));
    }
}
