//! The overlay pill on X11, where ADR 0014 allows one: today's capsule with
//! the mode's glyph, a 14-bar level meter and a label, in an override-redirect
//! window with an empty input shape, so it never takes focus or a click.
//!
//! The shapes are painted by `pilldraw`, which the Windows pill uses too. The
//! label is drawn by the X server with one of its own fonts and read back as
//! a mask, so no font library is linked. It fades in and out and changes
//! width as today's does (`pill::Motion`), unless the desktop asks for no
//! animation: the opacity goes to the compositing manager as the window's
//! `_NET_WM_WINDOW_OPACITY`, so on a session with none the pill comes and
//! goes whole. It sits on the monitor the focused window is on, as RandR
//! lists them, and on the whole screen where RandR lists none. There is no
//! shadow. It is drawn at the scale `Xft.dpi` names, which is where a
//! desktop that scales its displays tells X clients so.

use super::Pill;
use crate::audio::Level;
use crate::pill::{Frame, Motion};
use crate::pilldraw::{self, Area, Bars, Label, Layout, DARK, HEIGHT, LIGHT, MIN_WIDTH};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape;
use x11rb::protocol::shape::ConnectionExt as _;
use x11rb::protocol::xproto::{
    self, ConnectionExt as _, CreateGCAux, CreateWindowAux, ImageFormat, VisualClass, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const FRAME: Duration = Duration::from_millis(33);
/// The window's name, for whoever lists windows. Nothing shows it.
pub const PILL_NAME: &str = "Cadent pill";
const FONTS: [&str; 4] = [
    "-*-helvetica-bold-r-normal-*-12-*-*-*-*-*-iso8859-1",
    "-misc-fixed-bold-r-normal-*-13-*-*-*-*-*-iso8859-1",
    "7x13bold",
    "fixed",
];

/// How many pixels a unit is, which X has one way to say: `Xft.dpi` in the
/// server's resources, where a desktop that scales its displays writes the
/// scale it gives X clients (96 is one to one). Read once, when the pill's
/// window is made.
static SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();

fn scale() -> f32 {
    *SCALE.get().unwrap_or(&1.0)
}

/// The scale `Xft.dpi` names, in quarters, and never under one.
fn scale_in(resources: &str) -> f32 {
    resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|dpi| dpi.trim().parse::<f32>().ok())
        .map_or(1.0, |dpi| ((dpi / 96.0 * 4.0).round() / 4.0).clamp(1.0, 4.0))
}

/// A mask made larger by `by`, each new pixel taken from between its four
/// nearest. The server's fonts come in one size, so a label is drawn small
/// and grown.
fn grown(label: Label, by: f32) -> Label {
    if by <= 1.0 || label.width == 0 || label.height == 0 {
        return label;
    }
    let (width, height) = (
        (label.width as f32 * by).round() as usize,
        (label.height as f32 * by).round() as usize,
    );
    let at = |x: usize, y: usize| {
        label.coverage[y.min(label.height - 1) * label.width + x.min(label.width - 1)] as f32
    };
    let mut coverage = Vec::with_capacity(width * height);
    for y in 0..height {
        let sy = ((y as f32 + 0.5) / by - 0.5).max(0.0);
        let (y0, fy) = (sy as usize, sy.fract());
        for x in 0..width {
            let sx = ((x as f32 + 0.5) / by - 0.5).max(0.0);
            let (x0, fx) = (sx as usize, sx.fract());
            let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx;
            let bottom = at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx;
            coverage.push((top * (1.0 - fy) + bottom * fy).round() as u8);
        }
    }
    Label {
        width,
        height,
        coverage,
    }
}

fn label_room(frame: &Frame) -> f32 {
    pilldraw::label_room(frame, scale())
}

fn layout(frame: &Frame, label_width: f32) -> Layout {
    pilldraw::layout(frame, label_width, scale())
}

/// The pill's top-left corner on a display: centred on the anchor when the
/// user chose one, else centred and 80 above the bottom, and wholly on it.
fn origin(display: Area, anchor: Option<(f64, f64)>, width: u16, height: u16) -> (i16, i16) {
    let (left, top) = pilldraw::origin(display, anchor, width as i32, height as i32, scale());
    (left as i16, top as i16)
}

/// The monitor a point is on, or the first of them when it is on none, or
/// the whole screen when there are none.
fn display_of(monitors: &[Area], point: Option<(i32, i32)>, screen: Area) -> Area {
    let holds =
        |area: &&Area| point.is_some_and(|(x, y)| x >= area.0 && x < area.2 && y >= area.1 && y < area.3);
    monitors
        .iter()
        .find(holds)
        .or(monitors.first())
        .copied()
        .unwrap_or(screen)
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
    /// What the pill is to show. `None` is hidden, or on its way out.
    shown: Option<Shown>,
    /// What it showed last, kept to draw while it fades away.
    leaving: Option<Shown>,
    motion: Motion,
    /// Whether the desktop wants animations, as the painter last read it.
    still: bool,
    bars: Bars,
    anchor: Option<(f64, f64)>,
    light: bool,
    level: Level,
    mapped: bool,
    /// The width the window was last given.
    drawn_width: i32,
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
    opacity: u32,
    active: u32,
}

impl Window {
    fn open() -> Result<Window, String> {
        let err = |e: &dyn std::fmt::Display| e.to_string();
        let (conn, number) = x11rb::connect(None).map_err(|e| err(&e))?;
        let screen = conn.setup().roots[number].clone();
        let resources = conn
            .get_property(
                false,
                screen.root,
                xproto::AtomEnum::RESOURCE_MANAGER,
                xproto::AtomEnum::STRING,
                0,
                1 << 16,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| String::from_utf8_lossy(&reply.value).into_owned())
            .unwrap_or_default();
        let _ = SCALE.set(scale_in(&resources));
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
        let _ = conn.change_property8(
            xproto::PropMode::REPLACE,
            window,
            xproto::AtomEnum::WM_NAME,
            xproto::AtomEnum::STRING,
            PILL_NAME.as_bytes(),
        );
        let opacity = conn
            .intern_atom(false, b"_NET_WM_WINDOW_OPACITY")
            .map_err(|e| err(&e))?
            .reply()
            .map_err(|e| err(&e))?
            .atom;
        let active = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .map_err(|e| err(&e))?
            .reply()
            .map_err(|e| err(&e))?
            .atom;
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
            opacity,
            active,
        })
    }

    /// The middle of the window that has the focus, on the root window: the
    /// one the window manager names, or the one the server gives the keys to.
    fn focus_centre(&self) -> Option<(i32, i32)> {
        let named = self
            .conn
            .get_property(false, self.root, self.active, xproto::AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()
            .and_then(|reply| reply.value32().and_then(|mut ids| ids.next()))
            .filter(|id| *id > 1);
        let window = match named {
            Some(id) => id,
            None => self.conn.get_input_focus().ok()?.reply().ok()?.focus,
        };
        if window <= 1 || window == self.root {
            return None;
        }
        let size = self.conn.get_geometry(window).ok()?.reply().ok()?;
        let corner = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((
            corner.dst_x as i32 + size.width as i32 / 2,
            corner.dst_y as i32 + size.height as i32 / 2,
        ))
    }

    /// The display the pill belongs on now.
    fn display(&self) -> Area {
        let monitors: Vec<Area> = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| {
                reply
                    .monitors
                    .iter()
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| {
                        let (x, y) = (m.x as i32, m.y as i32);
                        (x, y, x + m.width as i32, y + m.height as i32)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let screen = (0, 0, self.screen.0 as i32, self.screen.1 as i32);
        display_of(&monitors, self.focus_centre(), screen)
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
        while measured.overall_width as f32 * scale() > room && latin.len() > 4 {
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
        let drawn = Label {
            width: width as usize,
            height: height as usize,
            coverage,
        };
        Some(grown(drawn, scale()))
    }

    fn hide(&self) {
        let _ = self.conn.unmap_window(self.window);
        let _ = self.conn.flush();
    }

    /// One frame of `shown`, in a capsule `width` wide and `opacity` opaque.
    /// `placed` is false when the window is not on screen yet or its width
    /// has changed, and it is then put where it belongs.
    #[allow(clippy::too_many_arguments)]
    fn present(
        &self,
        shown: &Shown,
        bars: &Bars,
        anchor: Option<(f64, f64)>,
        light: bool,
        width: f32,
        opacity: f32,
        placed: bool,
    ) {
        let plan = &shown.plan.at_width(width);
        let theme = if light { &LIGHT } else { &DARK };
        let pixels = pilldraw::painted(&shown.frame, bars, shown.label.as_ref(), plan, scale(), theme);
        let _ = self.conn.change_property32(
            xproto::PropMode::REPLACE,
            self.window,
            self.opacity,
            xproto::AtomEnum::CARDINAL,
            &[(opacity.clamp(0.0, 1.0) as f64 * u32::MAX as f64) as u32],
        );
        if !placed {
            let (x, y) = origin(self.display(), anchor, plan.width as u16, plan.height as u16);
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
                &capsule_outline(plan.width as u16, plan.height as u16),
            );
            let _ = self.conn.map_window(self.window);
        }
        let _ = self.conn.put_image(
            ImageFormat::Z_PIXMAP,
            self.window,
            self.gc,
            plan.width as u16,
            plan.height as u16,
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

/// Paint while there is something to show: at thirty frames a second while
/// a meter is moving or the pill is coming, going or changing width, and
/// once otherwise. Sleep on the condition while hidden.
fn animate(window: &Window, shared: &(Mutex<State>, Condvar)) {
    let desktop = super::desktop_settings::DesktopSettings::connect().ok();
    let (lock, changed) = shared;
    let mut last = Instant::now();
    let mut state = lock.lock().unwrap();
    loop {
        state.still = desktop.as_ref().is_some_and(|desktop| !desktop.animations());
        if state.shown.is_none() && (state.leaving.is_none() || state.motion.gone()) {
            state.leaving = None;
            if state.mapped {
                window.hide();
                state.mapped = false;
            }
            state = changed.wait(state).unwrap();
            last = Instant::now();
            continue;
        }
        let now = Instant::now();
        let elapsed = ((now - last).as_secs_f32() * 1000.0).max(1.0);
        last = now;
        state.motion.advance(elapsed);
        let meter = state.shown.as_ref().and_then(|shown| shown.frame.meter);
        if let Some(mode) = meter {
            let rms = state.level.get();
            state.bars.advance(mode, rms, elapsed);
        }
        let (width, opacity) = (state.motion.width(), state.motion.opacity());
        let placed = state.mapped && state.drawn_width == width.round() as i32;
        if let Some(shown) = state.shown.as_ref().or(state.leaving.as_ref()) {
            window.present(
                shown,
                &state.bars,
                state.anchor,
                state.light,
                width,
                opacity,
                placed,
            );
        }
        state.mapped = true;
        state.drawn_width = width.round() as i32;
        if state.shown.is_none() && state.motion.gone() {
            continue;
        }
        state = if meter.is_some() || state.motion.moving() {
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
        let animate = !state.still;
        match &shown {
            Some(new) => {
                let recording = new.frame.state == crate::pill::State::Recording;
                state.motion.show(new.plan.width as f32, !recording, animate);
                if state.shown.as_ref().map(|old| old.frame.meter) != Some(new.frame.meter) {
                    state.bars = Bars::default();
                }
                state.leaving = None;
            }
            None => {
                state.motion.hide(animate);
                state.bars = Bars::default();
                if let Some(last) = state.shown.take() {
                    state.leaving = Some(last);
                }
            }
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
    use crate::pill::{frame, Meter, State as PillState};
    use crate::pilldraw::PAD;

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
    fn the_scale_is_the_servers_dpi_over_ninety_six_in_quarters() {
        assert_eq!(scale_in(""), 1.0);
        assert_eq!(scale_in("Xcursor.size:\t24\nXft.dpi:\t96\n"), 1.0);
        assert_eq!(scale_in("Xft.dpi:\t182\n"), 2.0);
        assert_eq!(scale_in("Xft.dpi:\t144\n"), 1.5);
        assert_eq!(scale_in("Xft.dpi:\t48\n"), 1.0);
        assert_eq!(scale_in("Xft.dpi:\tmany\n"), 1.0);
    }

    #[test]
    fn a_label_grows_with_the_scale_and_keeps_its_ink() {
        let small = Label {
            width: 2,
            height: 1,
            coverage: vec![0, 255],
        };
        let large = grown(small, 2.0);
        assert_eq!((large.width, large.height), (4, 2));
        assert_eq!(large.coverage[0], 0);
        assert_eq!(large.coverage[3], 255);
        assert!(large.coverage[1] < large.coverage[2]);
        let same = grown(
            Label {
                width: 1,
                height: 1,
                coverage: vec![9],
            },
            1.0,
        );
        assert_eq!(same.coverage, vec![9]);
    }

    #[test]
    fn the_pill_sits_low_and_centred_unless_it_was_put_somewhere() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(origin(screen, None, 132, 40), (894, 960));
        assert_eq!(origin(screen, Some((0.0, 0.0)), 132, 40), (0, 0));
        assert_eq!(origin(screen, Some((1.0, 1.0)), 132, 40), (1788, 1040));
    }

    #[test]
    fn the_pill_goes_to_the_monitor_the_focused_window_is_on() {
        let (left, right, both) = ((0, 0, 1920, 1080), (1920, 0, 3520, 900), (0, 0, 3520, 1080));
        let monitors = [left, right];
        assert_eq!(display_of(&monitors, Some((2500, 400)), both), right);
        assert_eq!(display_of(&monitors, Some((100, 100)), both), left);
        assert_eq!(display_of(&monitors, Some((2500, 1000)), both), left);
        assert_eq!(display_of(&monitors, None, both), left);
        assert_eq!(display_of(&[], Some((2500, 400)), both), both);
        assert_eq!(origin(right, None, 132, 40), (2654, 780));
    }

    #[test]
    fn a_frame_paints_a_capsule_with_ink_in_it() {
        let recording = frame(PillState::Recording, true, "");
        let plan = layout(&recording, 0.0);
        let mut bars = Bars::default();
        bars.advance(Meter::Voice, 0.2, 33.0);
        let pixels = pilldraw::painted(&recording, &bars, None, &plan, scale(), &DARK);
        assert_eq!(pixels.len(), plan.width as usize * plan.height as usize * 4);
        let alpha = |x: usize, y: usize| pixels[(y * plan.width as usize + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(plan.width as usize / 2, plan.height as usize / 2), 255);
        let outline = capsule_outline(plan.width as u16, plan.height as u16);
        assert_eq!(outline.len(), 40);
        assert!(outline[0].width < outline[20].width && outline[20].width == plan.width as u16);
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
