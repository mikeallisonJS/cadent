//! The overlay pill on X11, where ADR 0014 allows one: today's capsule with
//! the mode's glyph, a 14-bar level meter and a label, in an override-redirect
//! window with an empty input shape, so it never takes focus or a click.
//!
//! The shapes are painted here, with the painter the Windows pill uses. The
//! label is drawn by the X server with one of its own fonts and read back as
//! a mask, so no font library is linked. There is no shadow and no fade, the
//! pill sits on the whole screen and not on the focused window's monitor, and
//! it is drawn at one pixel per unit whatever the display's scale.

#[allow(dead_code)]
#[path = "win32/paint.rs"]
mod paint;

use super::Pill;
use crate::audio::Level;
use crate::pill::{meter_scale, Frame, Glyph, LabelStyle, Meter};
use paint::{Canvas, Colour, Rect};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape;
use x11rb::protocol::shape::ConnectionExt as _;
use x11rb::protocol::xproto::{
    self, ConnectionExt as _, CreateGCAux, CreateWindowAux, ImageFormat, VisualClass, WindowClass,
};
use x11rb::rust_connection::RustConnection;

const FRAME: Duration = Duration::from_millis(33);
const HEIGHT: f32 = 40.0;
const MIN_WIDTH: f32 = 132.0;
const MAX_WIDTH: f32 = 280.0;
const MARGIN_BOTTOM: f32 = 80.0;
const PAD: f32 = 14.0;
const GLYPH: f32 = 18.0;
const GAP: f32 = 10.0;
const BARS: usize = 14;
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
const SPECTRUM: [f32; BARS] = [
    0.45, 0.62, 0.80, 0.95, 1.00, 0.92, 0.78, 0.70, 0.82, 0.95, 0.86, 0.68, 0.52, 0.40,
];
const FONTS: [&str; 4] = [
    "-*-helvetica-bold-r-normal-*-12-*-*-*-*-*-iso8859-1",
    "-misc-fixed-bold-r-normal-*-13-*-*-*-*-*-iso8859-1",
    "7x13bold",
    "fixed",
];

struct Theme {
    surface: Colour,
    border: Colour,
    text: Colour,
    dim: Colour,
    danger: Colour,
    meter: (Colour, Colour),
    silent: Colour,
}

const DARK: Theme = Theme {
    surface: Colour::rgb(0x15121c, 248.0 / 255.0),
    border: Colour::rgb(0xffffff, 0.14),
    text: Colour::rgb(0xf3f0fa, 1.0),
    dim: Colour::rgb(0xb6adce, 1.0),
    danger: Colour::rgb(0xff7a7a, 1.0),
    meter: (Colour::rgb(0x9678ff, 1.0), Colour::rgb(0x7a5cff, 1.0)),
    silent: Colour::rgb(0x56506b, 1.0),
};

const LIGHT: Theme = Theme {
    surface: Colour::rgb(0x262130, 250.0 / 255.0),
    border: Colour::rgb(0xffffff, 0.14),
    text: Colour::rgb(0xf6f4fb, 1.0),
    dim: Colour::rgb(0xc2bad6, 1.0),
    danger: Colour::rgb(0xff8a8a, 1.0),
    meter: (Colour::rgb(0xa88fff, 1.0), Colour::rgb(0x8b6dff, 1.0)),
    silent: Colour::rgb(0x6b6484, 1.0),
};

/// The bars of the meter, and what moves them. A voice attacks at once and
/// decays over a fifth of a second; waiting sweeps; two seconds of nothing
/// heard turns the meter grey.
#[derive(Default)]
struct Bars {
    heights: [f32; BARS],
    phase: f32,
    silent_for_ms: Option<f32>,
}

impl Bars {
    fn advance(&mut self, mode: Meter, rms: f32, elapsed_ms: f32) {
        self.phase += elapsed_ms / SWEEP_MS;
        match mode {
            Meter::Voice => {
                let level = meter_scale(rms);
                self.silent_for_ms =
                    (level <= SILENCE).then(|| self.silent_for_ms.unwrap_or(0.0) + elapsed_ms);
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

    fn silent(&self) -> bool {
        self.silent_for_ms.is_some_and(|ms| ms >= SILENCE_MS)
    }
}

#[derive(Debug, PartialEq)]
struct Layout {
    width: u16,
    height: u16,
    glyph_x: Option<f32>,
    meter_x: Option<f32>,
    label_x: Option<f32>,
}

fn label_room(frame: &Frame) -> f32 {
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
fn layout(frame: &Frame, label_width: f32) -> Layout {
    let parts = [
        frame.glyph.map(|_| GLYPH),
        frame.meter.map(|_| METER_WIDTH),
        (!frame.label.is_empty()).then_some(label_width),
    ];
    let shown = parts.iter().flatten().count() as f32;
    let content: f32 = parts.iter().flatten().sum::<f32>() + (shown - 1.0).max(0.0) * GAP;
    let width = (content + 2.0 * PAD).clamp(MIN_WIDTH, MAX_WIDTH);
    let mut cursor = (width - content) / 2.0;
    let mut place = |part: Option<f32>| {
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
        width: width.round() as u16,
        height: HEIGHT as u16,
    }
}

/// The pill's top-left corner: centred on the anchor when the user chose
/// one, else centred and 80 above the bottom, and wholly on the screen.
fn origin(screen: (u16, u16), anchor: Option<(f64, f64)>, width: u16, height: u16) -> (i16, i16) {
    let (w, h) = (screen.0 as f64, screen.1 as f64);
    let (cx, cy) = match anchor {
        Some((ax, ay)) => (ax * w, ay * h),
        None => (w / 2.0, h - MARGIN_BOTTOM as f64 - height as f64 / 2.0),
    };
    let left = (cx - width as f64 / 2.0).round().min(w - width as f64).max(0.0);
    let top = (cy - height as f64 / 2.0).round().min(h - height as f64).max(0.0);
    (left as i16, top as i16)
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

/// A label as the X server drew it: one byte of coverage per pixel.
struct Label {
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

/// What a frame looks like at one moment, as premultiplied BGRA.
fn painted(frame: &Frame, bars: &Bars, label: Option<&Label>, plan: &Layout, theme: &Theme) -> Vec<u8> {
    let (w, h) = (plan.width as f32, plan.height as f32);
    let mut canvas = Canvas::new(plan.width as usize, plan.height as usize);
    let whole = Rect { x: 0.0, y: 0.0, w, h };
    canvas.rounded_rect(whole, h / 2.0, theme.surface);
    canvas.rounded_rect(whole, h / 2.0, theme.border);
    let inner = Rect {
        x: 1.0,
        y: 1.0,
        w: w - 2.0,
        h: h - 2.0,
    };
    canvas.rounded_rect(
        inner,
        h / 2.0 - 1.0,
        Colour {
            alpha: 1.0,
            ..theme.surface
        },
    );
    if let (Some(kind), Some(x)) = (frame.glyph, plan.glyph_x) {
        glyph(&mut canvas, kind, x, (h - GLYPH) / 2.0, GLYPH / 24.0, theme);
    }
    if let Some(x) = plan.meter_x {
        for (index, value) in bars.heights.iter().enumerate() {
            let height = (value * BAR_SPAN).max(BAR_FLOOR);
            let colour = if bars.silent() {
                theme.silent
            } else {
                theme.meter.0.mix(theme.meter.1, index as f32 / (BARS - 1) as f32)
            };
            let bar = Rect {
                x: x + index as f32 * (BAR_WIDTH + BAR_GAP),
                y: (h - height) / 2.0,
                w: BAR_WIDTH,
                h: height,
            };
            canvas.rounded_rect(bar, BAR_RADIUS, colour);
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

/// The scanlines of a capsule as rectangles, for the window's outline where
/// no compositor is running to honour its alpha.
fn capsule_outline(width: u16, height: u16) -> Vec<xproto::Rectangle> {
    let radius = height as f32 / 2.0;
    (0..height)
        .map(|row| {
            let dy = row as f32 + 0.5 - radius;
            let inset = (radius - (radius * radius - dy * dy).max(0.0).sqrt()).round() as u16;
            xproto::Rectangle {
                x: inset as i16,
                y: row as i16,
                width: width.saturating_sub(2 * inset),
                height: 1,
            }
        })
        .collect()
}

struct Shown {
    frame: Frame,
    label: Option<Label>,
    plan: Layout,
}

#[derive(Default)]
struct State {
    shown: Option<Shown>,
    bars: Bars,
    anchor: Option<(f64, f64)>,
    light: bool,
    level: Level,
    mapped: bool,
}

struct Window {
    conn: RustConnection,
    window: u32,
    gc: u32,
    depth: u8,
    root: u32,
    root_depth: u8,
    screen: (u16, u16),
    font: Option<u32>,
}

impl Window {
    fn open() -> Result<Window, String> {
        let err = |e: &dyn std::fmt::Display| e.to_string();
        let (conn, number) = x11rb::connect(None).map_err(|e| err(&e))?;
        let screen = conn.setup().roots[number].clone();
        let argb = screen
            .allowed_depths
            .iter()
            .find(|d| d.depth == 32)
            .and_then(|d| {
                d.visuals
                    .iter()
                    .find(|v| v.class == VisualClass::TRUE_COLOR)
                    .map(|v| v.visual_id)
            });
        let window = conn.generate_id().map_err(|e| err(&e))?;
        let (depth, visual) = match argb {
            Some(visual) => (32, visual),
            None => (screen.root_depth, screen.root_visual),
        };
        let mut aux = CreateWindowAux::new()
            .override_redirect(1)
            .border_pixel(0)
            .background_pixel(0);
        if argb.is_some() {
            let colormap = conn.generate_id().map_err(|e| err(&e))?;
            conn.create_colormap(xproto::ColormapAlloc::NONE, colormap, screen.root, visual)
                .map_err(|e| err(&e))?;
            aux = aux.colormap(colormap);
        }
        conn.create_window(
            depth,
            window,
            screen.root,
            0,
            0,
            MIN_WIDTH as u16,
            HEIGHT as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )
        .map_err(|e| err(&e))?
        .check()
        .map_err(|e| err(&e))?;
        let gc = conn.generate_id().map_err(|e| err(&e))?;
        conn.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0))
            .map_err(|e| err(&e))?;
        if conn
            .extension_information(shape::X11_EXTENSION_NAME)
            .map_err(|e| err(&e))?
            .is_some()
        {
            conn.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                xproto::ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[],
            )
            .map_err(|e| err(&e))?;
        }
        let font = FONTS.iter().find_map(|name| {
            let id = conn.generate_id().ok()?;
            conn.open_font(id, name.as_bytes())
                .ok()?
                .check()
                .ok()
                .map(|()| id)
        });
        conn.flush().map_err(|e| err(&e))?;
        Ok(Window {
            conn,
            window,
            gc,
            depth,
            root: screen.root,
            root_depth: screen.root_depth,
            screen: (screen.width_in_pixels, screen.height_in_pixels),
            font,
        })
    }

    /// Have the server draw `text` white on black and read it back. The core
    /// protocol's fonts are Latin-1, so anything else is shown as `?`, and a
    /// label too wide for the pill ends in three dots.
    fn label(&self, text: &str, room: f32) -> Option<Label> {
        let font = self.font?;
        let mut latin: Vec<u8> = text
            .chars()
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .collect();
        let extents = |bytes: &[u8]| {
            let chars: Vec<xproto::Char2b> = bytes
                .iter()
                .map(|b| xproto::Char2b { byte1: 0, byte2: *b })
                .collect();
            self.conn.query_text_extents(font, &chars).ok()?.reply().ok()
        };
        let mut measured = extents(&latin)?;
        while measured.overall_width as f32 > room && latin.len() > 4 {
            latin.truncate(latin.len() - 4);
            latin.extend_from_slice(b"...");
            measured = extents(&latin)?;
        }
        let (width, height) = (
            measured.overall_width.max(1) as u16,
            (measured.font_ascent + measured.font_descent).max(1) as u16,
        );
        let pixmap = self.conn.generate_id().ok()?;
        let gc = self.conn.generate_id().ok()?;
        self.conn
            .create_pixmap(self.root_depth, pixmap, self.root, width, height)
            .ok()?;
        self.conn
            .create_gc(
                gc,
                pixmap,
                &CreateGCAux::new()
                    .foreground(0)
                    .background(0)
                    .font(font)
                    .graphics_exposures(0),
            )
            .ok()?;
        self.conn
            .poly_fill_rectangle(
                pixmap,
                gc,
                &[xproto::Rectangle {
                    x: 0,
                    y: 0,
                    width,
                    height,
                }],
            )
            .ok()?;
        self.conn
            .change_gc(gc, &xproto::ChangeGCAux::new().foreground(0x00FF_FFFF))
            .ok()?;
        self.conn
            .image_text8(
                pixmap,
                gc,
                0,
                measured.font_ascent,
                &latin[..latin.len().min(255)],
            )
            .ok()?;
        let image = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, width, height, !0)
            .ok()?
            .reply()
            .ok()?;
        let _ = self.conn.free_gc(gc);
        let _ = self.conn.free_pixmap(pixmap);
        let bytes_per_pixel = image.data.len() / (width as usize * height as usize).max(1);
        if bytes_per_pixel == 0 {
            return None;
        }
        let coverage = image
            .data
            .chunks_exact(bytes_per_pixel)
            .map(|pixel| pixel[0])
            .collect();
        Some(Label {
            width: width as usize,
            height: height as usize,
            coverage,
        })
    }

    fn hide(&self) {
        let _ = self.conn.unmap_window(self.window);
        let _ = self.conn.flush();
    }

    fn present(&self, shown: &Shown, bars: &Bars, anchor: Option<(f64, f64)>, light: bool, first: bool) {
        let plan = &shown.plan;
        let theme = if light { &LIGHT } else { &DARK };
        let pixels = painted(&shown.frame, bars, shown.label.as_ref(), plan, theme);
        if first {
            let (x, y) = origin(self.screen, anchor, plan.width, plan.height);
            let _ = self.conn.configure_window(
                self.window,
                &xproto::ConfigureWindowAux::new()
                    .x(x as i32)
                    .y(y as i32)
                    .width(plan.width as u32)
                    .height(plan.height as u32)
                    .stack_mode(xproto::StackMode::ABOVE),
            );
            let _ = self.conn.shape_rectangles(
                shape::SO::SET,
                shape::SK::BOUNDING,
                xproto::ClipOrdering::Y_SORTED,
                self.window,
                0,
                0,
                &capsule_outline(plan.width, plan.height),
            );
            let _ = self.conn.map_window(self.window);
        }
        let _ = self.conn.put_image(
            ImageFormat::Z_PIXMAP,
            self.window,
            self.gc,
            plan.width,
            plan.height,
            0,
            0,
            0,
            self.depth,
            &pixels,
        );
        let _ = self.conn.flush();
        while let Ok(Some(_)) = self.conn.poll_for_event() {}
    }
}

pub struct X11Pill {
    state: Arc<(Mutex<State>, Condvar)>,
    window: Arc<Window>,
}

impl X11Pill {
    pub fn new() -> Result<X11Pill, String> {
        let window = Arc::new(Window::open()?);
        let state: Arc<(Mutex<State>, Condvar)> = Arc::default();
        let (painter, shared) = (window.clone(), state.clone());
        std::thread::Builder::new()
            .name("cadent-x11-pill".into())
            .spawn(move || animate(&painter, &shared))
            .map_err(|e| e.to_string())?;
        Ok(X11Pill { state, window })
    }
}

/// Paint while there is something to show, at thirty frames a second while a
/// meter is moving and once otherwise; sleep on the condition while hidden.
fn animate(window: &Window, shared: &(Mutex<State>, Condvar)) {
    let (lock, changed) = shared;
    let mut last = Instant::now();
    let mut state = lock.lock().unwrap();
    loop {
        let moving = match &state.shown {
            None => {
                if state.mapped {
                    window.hide();
                    state.mapped = false;
                }
                state = changed.wait(state).unwrap();
                last = Instant::now();
                continue;
            }
            Some(shown) => shown.frame.meter,
        };
        let now = Instant::now();
        if let Some(mode) = moving {
            let rms = state.level.get();
            state.bars.advance(mode, rms, (now - last).as_secs_f32() * 1000.0);
        }
        last = now;
        let first = !state.mapped;
        if let Some(shown) = &state.shown {
            window.present(shown, &state.bars, state.anchor, state.light, first);
        }
        state.mapped = true;
        state = if moving.is_some() {
            changed.wait_timeout(state, FRAME).unwrap().0
        } else {
            changed.wait(state).unwrap()
        };
    }
}

impl Pill for X11Pill {
    fn show(&self, _state: super::PillState) {}

    fn show_frame(&self, frame: &Frame) {
        let shown = frame.visible().then(|| {
            let label = (!frame.label.is_empty())
                .then(|| self.window.label(&frame.label, label_room(frame)))
                .flatten();
            let plan = layout(frame, label.as_ref().map_or(0.0, |l| l.width as f32));
            Shown {
                frame: frame.clone(),
                label,
                plan,
            }
        });
        let (lock, changed) = &*self.state;
        let mut state = lock.lock().unwrap();
        let resized = match (&state.shown, &shown) {
            (Some(old), Some(new)) => old.plan.width != new.plan.width,
            _ => false,
        };
        if resized {
            self.window.hide();
            state.mapped = false;
        }
        if resized || shown.is_none() {
            state.bars = Bars::default();
        }
        state.shown = shown;
        changed.notify_all();
    }

    fn set_level(&self, level: Level) {
        self.state.0.lock().unwrap().level = level;
    }

    fn place(&self, anchor: Option<(f64, f64)>) {
        self.state.0.lock().unwrap().anchor = anchor;
    }

    fn set_theme(&self, theme: &str) {
        self.state.0.lock().unwrap().light = theme == "light";
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pill::{frame, State as PillState};

    #[test]
    fn a_recording_pill_holds_its_glyph_and_meter_and_a_long_failure_is_as_wide_as_a_pill_gets() {
        let recording = layout(&frame(PillState::Recording, false, ""), 0.0);
        assert_eq!((recording.width, recording.height), (137, 40));
        assert!(recording.glyph_x.is_some() && recording.meter_x.is_some() && recording.label_x.is_none());
        let failure = frame(PillState::Failure, false, "No speech heard");
        let wide = layout(&failure, 900.0);
        assert_eq!(wide.width, 280);
        assert!(label_room(&failure) < 280.0 - 2.0 * PAD);
        let paused = layout(&frame(PillState::Paused, false, ""), 46.0);
        assert_eq!(paused.label_x, Some((132.0 - 46.0) / 2.0));
    }

    #[test]
    fn the_pill_sits_low_and_centred_unless_it_was_put_somewhere() {
        assert_eq!(origin((1920, 1080), None, 132, 40), (894, 960));
        assert_eq!(origin((1920, 1080), Some((0.0, 0.0)), 132, 40), (0, 0));
        assert_eq!(origin((1920, 1080), Some((1.0, 1.0)), 132, 40), (1788, 1040));
    }

    #[test]
    fn a_frame_paints_a_capsule_with_ink_in_it() {
        let recording = frame(PillState::Recording, true, "");
        let plan = layout(&recording, 0.0);
        let mut bars = Bars::default();
        bars.advance(Meter::Voice, 0.2, 33.0);
        let pixels = painted(&recording, &bars, None, &plan, &DARK);
        assert_eq!(pixels.len(), plan.width as usize * plan.height as usize * 4);
        let alpha = |x: usize, y: usize| pixels[(y * plan.width as usize + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(plan.width as usize / 2, plan.height as usize / 2), 255);
        let outline = capsule_outline(plan.width, plan.height);
        assert_eq!(outline.len(), 40);
        assert!(outline[0].width < outline[20].width && outline[20].width == plan.width);
    }

    #[test]
    fn two_seconds_of_silence_greys_the_meter_and_a_voice_brings_it_back() {
        let mut bars = Bars::default();
        bars.advance(Meter::Voice, 0.0, 1999.0);
        assert!(!bars.silent());
        bars.advance(Meter::Voice, 0.0, 2.0);
        assert!(bars.silent());
        bars.advance(Meter::Voice, 0.3, 33.0);
        assert!(!bars.silent() && bars.heights[4] > 0.5);
    }
}
