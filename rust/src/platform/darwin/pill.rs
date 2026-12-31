//! Today's pill, measured: what sits where in a frame, how the meter moves,
//! and where on a display the capsule goes. Pure arithmetic in points, so it
//! is tested without a window; `shell.rs` paints what this lays out.
//!
//! The numbers are `cadent/overlay.py`'s, the same ones the Windows pill is
//! drawn to. They are written out here a second time because the first copy
//! lives in the Windows layer.

use crate::pill::{meter_scale, Frame, Meter};

pub const HEIGHT: f64 = 40.0;
pub const MIN_WIDTH: f64 = 132.0;
pub const MAX_WIDTH: f64 = 280.0;
pub const MARGIN_BOTTOM: f64 = 80.0;
pub const PAD: f64 = 14.0;
pub const GLYPH: f64 = 18.0;
pub const GAP: f64 = 10.0;
pub const BARS: usize = 14;
pub const BAR_WIDTH: f64 = 3.0;
pub const BAR_GAP: f64 = 3.0;
pub const BAR_RADIUS: f64 = 1.5;
pub const BAR_FLOOR: f64 = 3.0;
pub const BAR_SPAN: f64 = 22.0;
pub const FONT_POINTS: f64 = 13.0;
pub const FRAME_MS: u64 = 33;
const DECAY_MS: f32 = 200.0;
const SILENCE_MS: f32 = 2000.0;
const SILENCE: f32 = 0.02;
const SWEEP_MS: f32 = 900.0;
pub const METER_WIDTH: f64 = BARS as f64 * BAR_WIDTH + (BARS as f64 - 1.0) * BAR_GAP;

/// The shape a voice makes across the bars: louder in the middle.
const SPECTRUM: [f32; BARS] = [
    0.45, 0.62, 0.80, 0.95, 1.00, 0.92, 0.78, 0.70, 0.82, 0.95, 0.86, 0.68, 0.52, 0.40,
];

/// One of the pill's colours: `0xRRGGBB` and how opaque it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour(pub u32, pub f64);

impl Colour {
    pub fn channels(self) -> [f64; 4] {
        let part = |shift: u32| ((self.0 >> shift) & 0xFF) as f64 / 255.0;
        [part(16), part(8), part(0), self.1]
    }

    pub fn mix(self, other: Colour, amount: f64) -> Colour {
        let blend = |shift: u32| {
            let (a, b) = (
                ((self.0 >> shift) & 0xFF) as f64,
                ((other.0 >> shift) & 0xFF) as f64,
            );
            ((a + (b - a) * amount).round() as u32) << shift
        };
        Colour(
            blend(16) | blend(8) | blend(0),
            self.1 + (other.1 - self.1) * amount,
        )
    }
}

pub struct Theme {
    pub surface: Colour,
    pub border: Colour,
    pub text: Colour,
    pub dim: Colour,
    pub danger: Colour,
    pub meter: (Colour, Colour),
    pub silent: Colour,
}

pub const DARK: Theme = Theme {
    surface: Colour(0x15121c, 248.0 / 255.0),
    border: Colour(0xffffff, 0.14),
    text: Colour(0xf3f0fa, 1.0),
    dim: Colour(0xb6adce, 1.0),
    danger: Colour(0xff7a7a, 1.0),
    meter: (Colour(0x9678ff, 1.0), Colour(0x7a5cff, 1.0)),
    silent: Colour(0x56506b, 1.0),
};

pub const LIGHT: Theme = Theme {
    surface: Colour(0x262130, 250.0 / 255.0),
    border: Colour(0xffffff, 0.14),
    text: Colour(0xf6f4fb, 1.0),
    dim: Colour(0xc2bad6, 1.0),
    danger: Colour(0xff8a8a, 1.0),
    meter: (Colour(0xa88fff, 1.0), Colour(0x8b6dff, 1.0)),
    silent: Colour(0x6b6484, 1.0),
};

/// The bars of the meter, and what moves them.
#[derive(Default)]
pub struct Bars {
    pub heights: [f32; BARS],
    phase: f32,
    silent_for_ms: Option<f32>,
}

impl Bars {
    /// One frame. A voice attacks at once and decays over a fifth of a
    /// second, so the bars stay alive between syllables. Waiting sweeps.
    pub fn advance(&mut self, mode: Meter, rms: f32, elapsed_ms: f32) {
        self.phase += elapsed_ms / SWEEP_MS;
        match mode {
            Meter::Voice => {
                let level = meter_scale(rms);
                self.silent_for_ms = if level > SILENCE {
                    None
                } else {
                    Some(self.silent_for_ms.unwrap_or(0.0) + elapsed_ms)
                };
                let decay = elapsed_ms / DECAY_MS;
                for (height, profile) in self.heights.iter_mut().zip(SPECTRUM) {
                    let target = level * profile;
                    *height = if target >= *height {
                        target
                    } else {
                        target.max(*height - decay)
                    };
                }
            }
            Meter::Indeterminate => {
                self.silent_for_ms = None;
                for (index, height) in self.heights.iter_mut().enumerate() {
                    let offset = (index as f32 / BARS as f32 - self.phase).rem_euclid(1.0);
                    *height = (offset * std::f32::consts::TAU).cos().max(0.0).powi(3);
                }
            }
        }
    }

    /// Nothing heard for two seconds: the meter goes grey, which says the
    /// microphone is open and hearing nothing.
    pub fn silent(&self) -> bool {
        self.silent_for_ms.is_some_and(|ms| ms >= SILENCE_MS)
    }
}

/// Where each part of a frame sits, from the capsule's left edge.
#[derive(Debug, PartialEq)]
pub struct Layout {
    pub width: f64,
    pub glyph_x: Option<f64>,
    pub meter_x: Option<f64>,
    pub label_x: Option<f64>,
}

/// How wide a label may be before it is cut short.
pub fn label_room(frame: &Frame) -> f64 {
    let mut room = MAX_WIDTH - 2.0 * PAD;
    if frame.glyph.is_some() {
        room -= GLYPH + GAP;
    }
    if frame.meter.is_some() {
        room -= METER_WIDTH + GAP;
    }
    room.max(40.0)
}

/// Glyph, meter and label in that order, ten apart, centred in a capsule no
/// narrower than 132 and no wider than 280.
pub fn layout(frame: &Frame, label_width: f64) -> Layout {
    let parts = [
        frame.glyph.map(|_| GLYPH),
        frame.meter.map(|_| METER_WIDTH),
        (!frame.label.is_empty()).then_some(label_width),
    ];
    let shown = parts.iter().flatten().count() as f64;
    let content: f64 = parts.iter().flatten().sum::<f64>() + (shown - 1.0).max(0.0) * GAP;
    let width = (content + 2.0 * PAD).clamp(MIN_WIDTH, MAX_WIDTH);
    let mut cursor = (width - content) / 2.0;
    let mut place = |part: Option<f64>| {
        part.map(|w| {
            let at = cursor;
            cursor += w + GAP;
            at
        })
    };
    Layout {
        glyph_x: place(parts[0]),
        meter_x: place(parts[1]),
        label_x: place(parts[2]),
        width: width.round(),
    }
}

/// A display's work area as AppKit has it: the origin is its bottom-left
/// corner and `y` grows upwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The pill's bottom-left corner: centred on the anchor when the user chose
/// one, else centred and 80 above the bottom of the work area, and in either
/// case wholly on the display. An anchor is fractions of the work area from
/// its top-left corner, as `config.json` keeps it on every OS.
pub fn origin(work: WorkArea, anchor: Option<(f64, f64)>, width: f64) -> (f64, f64) {
    let (cx, cy) = match anchor {
        Some((ax, ay)) => (work.x + ax * work.width, work.y + (1.0 - ay) * work.height),
        None => (work.x + work.width / 2.0, work.y + MARGIN_BOTTOM + HEIGHT / 2.0),
    };
    let left = (cx - width / 2.0).round();
    let bottom = (cy - HEIGHT / 2.0).round();
    (
        left.min(work.x + work.width - width).max(work.x),
        bottom.min(work.y + work.height - HEIGHT).max(work.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pill::{frame, State};

    const WORK: WorkArea = WorkArea {
        x: 0.0,
        y: 90.0,
        width: 1512.0,
        height: 859.0,
    };

    #[test]
    fn the_parts_sit_in_order_and_the_capsule_keeps_its_bounds() {
        let recording = layout(&frame(State::Recording, false, ""), 0.0);
        assert_eq!(recording.width, GLYPH + GAP + METER_WIDTH + 2.0 * PAD);
        let (glyph, meter) = (recording.glyph_x.unwrap(), recording.meter_x.unwrap());
        assert_eq!((glyph, meter - glyph), (PAD, GLYPH + GAP));
        assert_eq!(recording.label_x, None);

        let cleaning = layout(&frame(State::Cleaning, true, ""), 70.0);
        assert!(cleaning.width > MIN_WIDTH && cleaning.width <= MAX_WIDTH);
        assert!(cleaning.label_x.unwrap() > cleaning.meter_x.unwrap() + METER_WIDTH);

        let failure = frame(
            State::Failure,
            false,
            "a failure with a great deal to say for itself",
        );
        assert_eq!(layout(&failure, label_room(&failure)).width, MAX_WIDTH);
        let paused = layout(&frame(State::Paused, false, ""), 44.0);
        assert_eq!(
            (paused.width, paused.glyph_x, paused.label_x),
            (MIN_WIDTH, None, Some(44.0))
        );
    }

    #[test]
    fn the_pill_goes_above_the_dock_or_where_it_was_put() {
        assert_eq!(origin(WORK, None, 132.0), (690.0, 170.0));
        let (x, y) = origin(WORK, Some((0.5, 0.25)), 132.0);
        assert_eq!(x, 690.0);
        assert_eq!(y, (90.0f64 + 0.75 * 859.0 - 20.0).round());
        assert_eq!(origin(WORK, Some((0.0, 1.0)), 132.0), (0.0, 90.0));
        assert_eq!(
            origin(WORK, Some((1.0, 0.0)), 132.0),
            (1512.0 - 132.0, 90.0 + 859.0 - 40.0)
        );
    }

    #[test]
    fn a_voice_attacks_at_once_decays_slowly_and_goes_grey_after_two_silent_seconds() {
        let mut bars = Bars::default();
        bars.advance(Meter::Voice, 0.5, 33.0);
        let loud = bars.heights[4];
        assert!(loud > 0.9);
        bars.advance(Meter::Voice, 0.0, 33.0);
        assert!(bars.heights[4] < loud && bars.heights[4] > loud - 0.2);
        assert!(!bars.silent());
        for _ in 0..61 {
            bars.advance(Meter::Voice, 0.0, 33.0);
        }
        assert!(bars.silent());
        assert!(bars.heights.iter().all(|h| *h == 0.0));
        bars.advance(Meter::Voice, 0.5, 33.0);
        assert!(!bars.silent());
    }

    #[test]
    fn waiting_sweeps_across_the_bars() {
        let mut bars = Bars::default();
        bars.advance(Meter::Indeterminate, 0.0, 100.0);
        let first = bars.heights;
        bars.advance(Meter::Indeterminate, 0.0, 300.0);
        assert_ne!(first, bars.heights);
        assert!(bars.heights.iter().all(|h| (0.0..=1.0).contains(h)));
        assert!(!bars.silent());
    }

    #[test]
    fn a_colour_is_its_channels_and_mixes_evenly() {
        assert_eq!(Colour(0xff8000, 0.5).channels(), [1.0, 128.0 / 255.0, 0.0, 0.5]);
        assert_eq!(
            Colour(0x000000, 1.0).mix(Colour(0xff00ff, 1.0), 0.0),
            Colour(0x000000, 1.0)
        );
        assert_eq!(
            Colour(0x000000, 1.0).mix(Colour(0xfe00fe, 0.0), 0.5),
            Colour(0x7f007f, 0.5)
        );
    }
}
