//! The pill's look, the same on every platform that paints it itself: the
//! capsule, the mode's glyph, the 14-bar meter and where a label goes, from
//! `cadent/overlay.py`. Windows and X11 each own a window, a way to put
//! pixels in it and a way to draw the label's letters; everything between a
//! frame and its pixels is here. `scale` is the display's: 1.0 is one pixel
//! to a unit.

use crate::paint::{Canvas, Colour, Rect};
use crate::pill::{meter_scale, Frame, Glyph, LabelStyle, Meter};

pub(crate) const HEIGHT: f32 = 40.0;
pub(crate) const MIN_WIDTH: f32 = 132.0;
pub(crate) const MAX_WIDTH: f32 = 280.0;
const MARGIN_BOTTOM: f32 = 80.0;
pub(crate) const PAD: f32 = 14.0;
pub(crate) const GLYPH: f32 = 18.0;
pub(crate) const GAP: f32 = 10.0;
pub(crate) const BARS: usize = 14;
const BAR_WIDTH: f32 = 3.0;
const BAR_GAP: f32 = 3.0;
const BAR_RADIUS: f32 = 1.5;
const BAR_FLOOR: f32 = 3.0;
const BAR_SPAN: f32 = 22.0;
const DECAY_MS: f32 = 200.0;
const SILENCE_MS: f32 = 2000.0;
const SILENCE: f32 = 0.02;
const SWEEP_MS: f32 = 900.0;
const METER_WIDTH: f32 = BARS as f32 * BAR_WIDTH + (BARS as f32 - 1.0) * BAR_GAP;

/// The shape a voice makes across the bars: louder in the middle.
const SPECTRUM: [f32; BARS] = [
    0.45, 0.62, 0.80, 0.95, 1.00, 0.92, 0.78, 0.70, 0.82, 0.95, 0.86, 0.68, 0.52, 0.40,
];

pub(crate) struct Theme {
    surface: Colour,
    border: Colour,
    text: Colour,
    dim: Colour,
    danger: Colour,
    meter: (Colour, Colour),
    silent: Colour,
}

pub(crate) const DARK: Theme = Theme {
    surface: Colour::rgb(0x15121c, 248.0 / 255.0),
    border: Colour::rgb(0xffffff, 0.14),
    text: Colour::rgb(0xf3f0fa, 1.0),
    dim: Colour::rgb(0xb6adce, 1.0),
    danger: Colour::rgb(0xff7a7a, 1.0),
    meter: (Colour::rgb(0x9678ff, 1.0), Colour::rgb(0x7a5cff, 1.0)),
    silent: Colour::rgb(0x56506b, 1.0),
};

pub(crate) const LIGHT: Theme = Theme {
    surface: Colour::rgb(0x262130, 250.0 / 255.0),
    border: Colour::rgb(0xffffff, 0.14),
    text: Colour::rgb(0xf6f4fb, 1.0),
    dim: Colour::rgb(0xc2bad6, 1.0),
    danger: Colour::rgb(0xff8a8a, 1.0),
    meter: (Colour::rgb(0xa88fff, 1.0), Colour::rgb(0x8b6dff, 1.0)),
    silent: Colour::rgb(0x6b6484, 1.0),
};

/// The bars of the meter, and what moves them.
#[derive(Default)]
pub(crate) struct Bars {
    pub heights: [f32; BARS],
    phase: f32,
    silent_for_ms: Option<f32>,
}

impl Bars {
    /// One frame. A voice attacks at once and decays over a fifth of a
    /// second, so the bars stay alive between syllables. Waiting sweeps.
    pub(crate) fn advance(&mut self, mode: Meter, rms: f32, elapsed_ms: f32) {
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
    pub(crate) fn silent(&self) -> bool {
        self.silent_for_ms.is_some_and(|ms| ms >= SILENCE_MS)
    }
}

/// Where each part of a frame sits, in pixels at this scale.
#[derive(Debug, PartialEq)]
pub(crate) struct Layout {
    pub width: i32,
    pub height: i32,
    pub glyph_x: Option<f32>,
    pub meter_x: Option<f32>,
    pub label_x: Option<f32>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Layout {
    /// The same parts in a capsule of another width, still centred: the pill
    /// on its way from one width to the next.
    pub(crate) fn at_width(&self, width: f32) -> Layout {
        let width = width.round() as i32;
        let shift = (width - self.width) as f32 / 2.0;
        Layout {
            width,
            height: self.height,
            glyph_x: self.glyph_x.map(|x| x + shift),
            meter_x: self.meter_x.map(|x| x + shift),
            label_x: self.label_x.map(|x| x + shift),
        }
    }
}

/// How wide a label may be before it is cut short.
pub(crate) fn label_room(frame: &Frame, scale: f32) -> f32 {
    let mut room = MAX_WIDTH - 2.0 * PAD;
    if frame.glyph.is_some() {
        room -= GLYPH + GAP;
    }
    if frame.meter.is_some() {
        room -= METER_WIDTH + GAP;
    }
    room.max(40.0) * scale
}

/// Glyph, meter and label in that order, ten apart, centred in a capsule no
/// narrower than 132 and no wider than 280.
pub(crate) fn layout(frame: &Frame, label_width: f32, scale: f32) -> Layout {
    let parts = [
        frame.glyph.map(|_| GLYPH * scale),
        frame.meter.map(|_| METER_WIDTH * scale),
        (!frame.label.is_empty()).then_some(label_width),
    ];
    let shown = parts.iter().flatten().count() as f32;
    let content: f32 = parts.iter().flatten().sum::<f32>() + (shown - 1.0).max(0.0) * GAP * scale;
    let width = (content + 2.0 * PAD * scale).clamp(MIN_WIDTH * scale, MAX_WIDTH * scale);
    let mut cursor = (width - content) / 2.0;
    let mut place = |part: Option<f32>| {
        part.map(|w| {
            let at = cursor;
            cursor += w + GAP * scale;
            at
        })
    };
    Layout {
        glyph_x: place(parts[0]),
        meter_x: place(parts[1]),
        label_x: place(parts[2]),
        width: width.round() as i32,
        height: (HEIGHT * scale).round() as i32,
    }
}

/// A display's work area: left, top, right, bottom.
pub(crate) type Area = (i32, i32, i32, i32);

/// The pill's top-left corner on a display's work area: centred on the
/// anchor when the user chose one, else centred and 80 above the bottom, and
/// in either case wholly on the display.
pub(crate) fn origin(
    work: Area,
    anchor: Option<(f64, f64)>,
    width: i32,
    height: i32,
    scale: f32,
) -> (i32, i32) {
    let (left_edge, top_edge, right_edge, bottom_edge) = work;
    let (w, h) = ((right_edge - left_edge) as f64, (bottom_edge - top_edge) as f64);
    let (cx, cy) = match anchor {
        Some((ax, ay)) => (left_edge as f64 + ax * w, top_edge as f64 + ay * h),
        None => (
            left_edge as f64 + w / 2.0,
            bottom_edge as f64 - (MARGIN_BOTTOM * scale) as f64 - height as f64 / 2.0,
        ),
    };
    let left = (cx - width as f64 / 2.0).round() as i32;
    let top = (cy - height as f64 / 2.0).round() as i32;
    (
        left.min(right_edge - width).max(left_edge),
        top.min(bottom_edge - height).max(top_edge),
    )
}

fn glyph(canvas: &mut Canvas, kind: Glyph, x: f32, y: f32, unit: f32, theme: &Theme) {
    let at = |rect: (f32, f32, f32, f32)| Rect {
        x: x + rect.0 * unit,
        y: y + rect.1 * unit,
        w: rect.2 * unit,
        h: rect.3 * unit,
    };
    if kind == Glyph::Warning {
        let point = |px: f32, py: f32| (x + px * unit, y + py * unit);
        canvas.triangle(
            [point(12.0, 2.4), point(23.0, 21.4), point(1.0, 21.4)],
            theme.danger,
        );
        let hole = Colour {
            alpha: 1.0,
            ..theme.surface
        };
        canvas.rounded_rect(at((10.9, 8.5, 2.2, 7.0)), unit, hole);
        canvas.circle(x + 12.0 * unit, y + 18.3 * unit, 1.3 * unit, hole);
        return;
    }
    let ink = theme.text;
    canvas.rounded_rect(at((9.48, 4.02, 5.04, 8.82)), 2.52 * unit, ink);
    canvas.lower_arc(x + 12.0 * unit, y + 10.74 * unit, 5.46 * unit, 1.68 * unit, ink);
    canvas.rounded_rect(at((11.16, 15.78, 1.68, 2.94)), 0.0, ink);
    canvas.rounded_rect(at((8.22, 18.38, 7.56, 1.85)), 0.92 * unit, ink);
    if kind == Glyph::Cleanup {
        for (width, line_y) in [(4.8, 7.5), (3.6, 12.0), (2.4, 16.5)] {
            canvas.rounded_rect(at((18.6, line_y, width, 2.0)), unit, ink);
        }
    }
}

/// A label as the platform drew it: one byte of coverage for each pixel.
pub(crate) struct Label {
    pub width: usize,
    pub height: usize,
    pub coverage: Vec<u8>,
}

/// What a frame looks like at one moment, as premultiplied BGRA.
pub(crate) fn painted(
    frame: &Frame,
    bars: &Bars,
    label: Option<&Label>,
    plan: &Layout,
    scale: f32,
    theme: &Theme,
) -> Vec<u8> {
    let (w, h) = (plan.width as f32, plan.height as f32);
    let mut canvas = Canvas::new(plan.width as usize, plan.height as usize);
    let whole = Rect { x: 0.0, y: 0.0, w, h };
    canvas.rounded_rect(whole, h / 2.0, theme.surface);
    canvas.rounded_rect(whole, h / 2.0, theme.border);
    let inner = Rect {
        x: scale,
        y: scale,
        w: w - 2.0 * scale,
        h: h - 2.0 * scale,
    };
    canvas.rounded_rect(
        inner,
        h / 2.0 - scale,
        Colour {
            alpha: 1.0,
            ..theme.surface
        },
    );
    if let (Some(kind), Some(x)) = (frame.glyph, plan.glyph_x) {
        glyph(
            &mut canvas,
            kind,
            x,
            (h - GLYPH * scale) / 2.0,
            GLYPH * scale / 24.0,
            theme,
        );
    }
    if let Some(x) = plan.meter_x {
        for (index, value) in bars.heights.iter().enumerate() {
            let height = (value * BAR_SPAN).max(BAR_FLOOR) * scale;
            let colour = if bars.silent() {
                theme.silent
            } else {
                theme.meter.0.mix(theme.meter.1, index as f32 / (BARS - 1) as f32)
            };
            let bar = Rect {
                x: x + index as f32 * (BAR_WIDTH + BAR_GAP) * scale,
                y: (h - height) / 2.0,
                w: BAR_WIDTH * scale,
                h: height,
            };
            canvas.rounded_rect(bar, BAR_RADIUS * scale, colour);
        }
    }
    if let (Some(label), Some(x)) = (label, plan.label_x) {
        let colour = match frame.label_style {
            LabelStyle::Plain => theme.text,
            LabelStyle::Muted => theme.dim,
            LabelStyle::Danger => theme.danger,
        };
        let top = ((h - label.height as f32) / 2.0).round() as i32;
        canvas.mask(x.round() as i32, top, label.width, &label.coverage, colour);
    }
    canvas.bgra()
}
