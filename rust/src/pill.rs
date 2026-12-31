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

/// Today's pill fades in over 100 ms and out over 180, and takes 150 to
/// change width. Recording appears at once: the pill must be there by the
/// time the first word is spoken.
pub const FADE_IN_MS: f32 = 100.0;
pub const FADE_OUT_MS: f32 = 180.0;
pub const WIDTH_MS: f32 = 150.0;

/// How opaque and how wide the pill is at this moment, on its way to where
/// it was last sent. A platform's pill calls `show` or `hide` when the frame
/// changes and `advance` on every tick of its timer, and draws at `opacity`
/// and `width`. With the system's animations off nothing is ever on its way:
/// every change lands at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    opacity: f32,
    shown: bool,
    width: f32,
    width_from: f32,
    width_to: f32,
    /// How far through the width change, 0 to 1.
    width_at: f32,
}

impl Default for Motion {
    fn default() -> Motion {
        Motion {
            opacity: 0.0,
            shown: false,
            width: 0.0,
            width_from: 0.0,
            width_to: 0.0,
            width_at: 1.0,
        }
    }
}

impl Motion {
    /// Send the pill to `width`, visible. `fade` is false for the states
    /// that appear at once; `animate` is the system's setting.
    pub fn show(&mut self, width: f32, fade: bool, animate: bool) {
        let from_nothing = self.opacity == 0.0;
        self.shown = true;
        if !fade || !animate {
            self.opacity = 1.0;
        }
        if from_nothing || !animate {
            (self.width, self.width_from, self.width_to, self.width_at) = (width, width, width, 1.0);
            return;
        }
        if self.width_to == width {
            return;
        }
        self.width_from = self.width;
        self.width_to = width;
        self.width_at = 0.0;
    }

    pub fn hide(&mut self, animate: bool) {
        self.shown = false;
        if !animate {
            self.opacity = 0.0;
        }
    }

    pub fn advance(&mut self, elapsed_ms: f32) {
        if self.shown {
            self.opacity = (self.opacity + elapsed_ms / FADE_IN_MS).min(1.0);
        } else {
            self.opacity = (self.opacity - elapsed_ms / FADE_OUT_MS).max(0.0);
        }
        if self.width_at < 1.0 {
            self.width_at = (self.width_at + elapsed_ms / WIDTH_MS).min(1.0);
            self.width = self.width_from + (self.width_to - self.width_from) * self.width_at;
        }
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// Whether another tick would change anything.
    pub fn moving(&self) -> bool {
        self.width_at < 1.0 || self.opacity != if self.shown { 1.0 } else { 0.0 }
    }

    /// Hidden, and finished fading.
    pub fn gone(&self) -> bool {
        !self.shown && self.opacity == 0.0
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;

    #[test]
    fn the_pill_fades_in_over_a_tenth_of_a_second_and_out_over_nearly_two() {
        let mut motion = Motion::default();
        assert!(motion.gone() && !motion.moving());
        motion.show(132.0, true, true);
        assert_eq!((motion.opacity(), motion.width()), (0.0, 132.0));
        motion.advance(50.0);
        assert_eq!(motion.opacity(), 0.5);
        assert!(motion.moving());
        motion.advance(80.0);
        assert_eq!(motion.opacity(), 1.0);
        assert!(!motion.moving());
        motion.hide(true);
        motion.advance(90.0);
        assert_eq!(motion.opacity(), 0.5);
        assert!(!motion.gone());
        motion.advance(100.0);
        assert!(motion.gone() && !motion.moving());
    }

    #[test]
    fn recording_is_there_at_once_and_still_fades_away() {
        let mut motion = Motion::default();
        motion.show(132.0, false, true);
        assert_eq!(motion.opacity(), 1.0);
        assert!(!motion.moving());
        motion.hide(true);
        assert!(motion.moving());
    }

    #[test]
    fn a_change_of_width_takes_150_ms_and_the_first_width_takes_none() {
        let mut motion = Motion::default();
        motion.show(132.0, true, true);
        motion.advance(200.0);
        motion.show(232.0, true, true);
        assert_eq!(motion.width(), 132.0);
        motion.advance(75.0);
        assert_eq!(motion.width(), 182.0);
        motion.show(232.0, true, true);
        motion.advance(75.0);
        assert_eq!(motion.width(), 232.0);
        assert!(!motion.moving());
    }

    #[test]
    fn a_frame_that_arrives_while_the_pill_is_leaving_brings_it_back_from_where_it_was() {
        let mut motion = Motion::default();
        motion.show(132.0, false, true);
        motion.hide(true);
        motion.advance(90.0);
        motion.show(132.0, true, true);
        assert_eq!(motion.opacity(), 0.5);
        motion.advance(50.0);
        assert_eq!(motion.opacity(), 1.0);
    }

    #[test]
    fn with_the_systems_animations_off_everything_lands_at_once() {
        let mut motion = Motion::default();
        motion.show(132.0, true, false);
        assert_eq!((motion.opacity(), motion.width()), (1.0, 132.0));
        motion.show(232.0, true, false);
        assert_eq!(motion.width(), 232.0);
        assert!(!motion.moving());
        motion.hide(false);
        assert!(motion.gone() && !motion.moving());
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
