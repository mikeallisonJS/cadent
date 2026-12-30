//! The pill, drawn to today's measurements: a 40-pixel capsule holding the
//! mode's glyph, a 14-bar meter and a label, in a layered window that takes
//! neither clicks nor focus. `cadent/overlay.py` is the reference; the
//! numbers are its theme tokens.
//!
//! It goes on the display of the window being dictated into, or failing that
//! the one under the pointer, at the place `config.json` names or else above
//! the taskbar. The meter moves at 30 frames a second while the pill is up
//! and nothing runs while it is not.

use super::paint::{Canvas, Colour, Rect};
use super::wide;
use crate::audio::Level;
use crate::pill::{meter_scale, Frame, Glyph, LabelStyle, Meter, State};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, HFONT,
    HMONITOR, MONITORINFO, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetCursorPos, GetForegroundWindow, SetWindowPos, ShowWindow, UpdateLayeredWindow,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub(crate) const PILL_CLASS: &str = "CadentPill";
pub(crate) const FRAME_MS: u32 = 33;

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
const SILENCE_MS: u128 = 2000;
const SILENCE: f32 = 0.02;
const SWEEP_MS: f32 = 900.0;
const FONT_PX: f32 = 13.33;
const METER_WIDTH: f32 = BARS as f32 * BAR_WIDTH + (BARS as f32 - 1.0) * BAR_GAP;

/// The shape a voice makes across the bars: louder in the middle.
const SPECTRUM: [f32; BARS] = [
    0.45, 0.62, 0.80, 0.95, 1.00, 0.92, 0.78, 0.70, 0.82, 0.95, 0.86, 0.68, 0.52, 0.40,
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
        self.silent_for_ms.is_some_and(|ms| ms as u128 >= SILENCE_MS)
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

/// The pill's top-left corner on a display's work area: centred on the
/// anchor when the user chose one, else centred and 80 above the bottom, and
/// in either case wholly on the display.
pub(crate) fn origin(
    work: &RECT,
    anchor: Option<(f64, f64)>,
    width: i32,
    height: i32,
    scale: f32,
) -> (i32, i32) {
    let (w, h) = ((work.right - work.left) as f64, (work.bottom - work.top) as f64);
    let (cx, cy) = match anchor {
        Some((ax, ay)) => (work.left as f64 + ax * w, work.top as f64 + ay * h),
        None => (
            work.left as f64 + w / 2.0,
            work.bottom as f64 - (MARGIN_BOTTOM * scale) as f64 - height as f64 / 2.0,
        ),
    };
    let left = (cx - width as f64 / 2.0).round() as i32;
    let top = (cy - height as f64 / 2.0).round() as i32;
    (
        left.min(work.right - width).max(work.left),
        top.min(work.bottom - height).max(work.top),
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

struct Label {
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

/// What a frame looks like at one moment, as premultiplied BGRA.
fn painted(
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

fn top_down_32(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { std::mem::zeroed() }
        },
        ..unsafe { std::mem::zeroed() }
    }
}

unsafe fn font(scale: f32, bold: bool) -> HFONT {
    CreateFontW(
        -(FONT_PX * scale).round() as i32,
        0,
        0,
        0,
        if bold { 600 } else { 400 },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        ANTIALIASED_QUALITY as u32,
        0,
        wide("Segoe UI").as_ptr(),
    )
}

/// Draw `text` in white on black with Windows' own text renderer and keep
/// the result as coverage. Text longer than `room` loses its end to an
/// ellipsis.
unsafe fn rendered(text: &str, room: f32, scale: f32, bold: bool) -> Label {
    let screen = GetDC(std::ptr::null_mut());
    let memory = CreateCompatibleDC(screen);
    let face = font(scale, bold);
    let previous_font = SelectObject(memory, face);
    let measure = |candidate: &str| -> SIZE {
        let units = wide(candidate);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(memory, units.as_ptr(), units.len() as i32 - 1, &mut size);
        size
    };
    let mut shown = text.to_string();
    let mut size = measure(&shown);
    let mut kept: Vec<char> = text.chars().collect();
    while size.cx as f32 > room && kept.len() > 1 {
        kept.pop();
        shown = format!("{}…", kept.iter().collect::<String>().trim_end());
        size = measure(&shown);
    }
    let (width, height) = (size.cx.max(1), size.cy.max(1));
    let info = top_down_32(width, height);
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bitmap = CreateDIBSection(
        std::ptr::null_mut(),
        &info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    let mut coverage = vec![0u8; (width * height) as usize];
    if !bitmap.is_null() && !bits.is_null() {
        let previous_bitmap = SelectObject(memory, bitmap);
        std::ptr::write_bytes(bits as *mut u8, 0, coverage.len() * 4);
        SetBkMode(memory, TRANSPARENT as i32);
        SetTextColor(memory, 0x00FF_FFFF);
        let mut area = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let mut units = wide(&shown);
        DrawTextW(
            memory,
            units.as_mut_ptr(),
            -1,
            &mut area,
            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let drawn = std::slice::from_raw_parts(bits as *const u8, coverage.len() * 4);
        for (slot, pixel) in coverage.iter_mut().zip(drawn.chunks_exact(4)) {
            *slot = pixel[1];
        }
        SelectObject(memory, previous_bitmap);
        DeleteObject(bitmap);
    }
    SelectObject(memory, previous_font);
    DeleteObject(face);
    DeleteDC(memory);
    ReleaseDC(std::ptr::null_mut(), screen);
    Label {
        width: width as usize,
        height: height as usize,
        coverage,
    }
}

/// The display to draw on: the one holding the window being dictated into,
/// else the one under the pointer, else the primary.
unsafe fn target_display() -> HMONITOR {
    let focused = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONULL);
    if !focused.is_null() {
        return focused;
    }
    let mut pointer = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pointer);
    MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY)
}

unsafe fn work_area_and_scale(display: HMONITOR) -> (RECT, f32) {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(display, &mut info);
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    GetDpiForMonitor(display, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
    (info.rcWork, dpi_x.max(96) as f32 / 96.0)
}

struct Placed {
    work: RECT,
    scale: f32,
}

/// The pill's window and everything it is showing.
pub(crate) struct Overlay {
    window: HWND,
    frame: Frame,
    bars: Bars,
    label: Option<Label>,
    placed: Option<Placed>,
    last_tick: Instant,
    pub anchor: Option<(f64, f64)>,
    pub level: Option<Level>,
    pub light: bool,
}

impl Overlay {
    pub(crate) fn new() -> Overlay {
        Overlay {
            window: std::ptr::null_mut(),
            frame: Frame::hidden(),
            bars: Bars::default(),
            label: None,
            placed: None,
            last_tick: Instant::now(),
            anchor: None,
            level: None,
            light: false,
        }
    }

    unsafe fn window(&mut self) -> HWND {
        if self.window.is_null() {
            self.window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                wide(PILL_CLASS).as_ptr(),
                wide("Cadent overlay").as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if self.window.is_null() {
                crate::warn!("no overlay pill: {}", std::io::Error::last_os_error());
            }
        }
        self.window
    }

    /// Whether the frame on show has something that moves.
    pub(crate) fn animated(&self) -> bool {
        self.frame.meter.is_some()
    }

    /// Show a frame, or hide the pill. The display is chosen when the pill
    /// comes up and kept until it goes, so it does not jump mid-dictation.
    pub(crate) unsafe fn show(&mut self, frame: Frame) {
        let window = self.window();
        if window.is_null() {
            return;
        }
        if frame.state == State::Hidden {
            self.frame = frame;
            self.placed = None;
            ShowWindow(window, SW_HIDE);
            return;
        }
        if self.placed.is_none() {
            let (work, scale) = work_area_and_scale(target_display());
            self.placed = Some(Placed { work, scale });
            self.bars = Bars::default();
        }
        if frame.meter == Some(Meter::Voice) && self.frame.state != State::Recording {
            self.bars = Bars::default();
        }
        let scale = self.placed.as_ref().map(|p| p.scale).unwrap_or(1.0);
        self.label = (!frame.label.is_empty()).then(|| {
            rendered(
                &frame.label,
                label_room(&frame, scale),
                scale,
                frame.label_style != LabelStyle::Muted,
            )
        });
        self.frame = frame;
        self.last_tick = Instant::now();
        self.draw();
        ShowWindow(window, SW_SHOWNOACTIVATE);
        SetWindowPos(
            window,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    /// One frame of the meter.
    pub(crate) unsafe fn tick(&mut self) {
        let Some(mode) = self.frame.meter else {
            return;
        };
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_tick).as_secs_f32() * 1000.0;
        self.last_tick = now;
        let heard = self.level.as_ref().map(Level::get).unwrap_or(0.0);
        self.bars.advance(mode, heard, elapsed.max(1.0));
        self.draw();
    }

    unsafe fn draw(&mut self) {
        let Some(placed) = &self.placed else {
            return;
        };
        let theme = if self.light { &LIGHT } else { &DARK };
        let label_width = self.label.as_ref().map(|l| l.width as f32).unwrap_or(0.0);
        let plan = layout(&self.frame, label_width, placed.scale);
        let pixels = painted(
            &self.frame,
            &self.bars,
            self.label.as_ref(),
            &plan,
            placed.scale,
            theme,
        );
        let (x, y) = origin(&placed.work, self.anchor, plan.width, plan.height, placed.scale);
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let info = top_down_32(plan.width, plan.height);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            std::ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if !bitmap.is_null() && !bits.is_null() {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
            let previous = SelectObject(memory, bitmap);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.window,
                screen,
                &POINT { x, y },
                &SIZE {
                    cx: plan.width,
                    cy: plan.height,
                },
                memory,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(memory, previous);
            DeleteObject(bitmap);
        }
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pill::frame;

    fn work() -> RECT {
        RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        }
    }

    #[test]
    fn the_parts_sit_in_order_and_the_capsule_keeps_its_bounds() {
        let recording = layout(&frame(State::Recording, false, ""), 0.0, 1.0);
        assert_eq!((recording.width, recording.height), (137, 40));
        assert_eq!(
            (recording.glyph_x, recording.meter_x, recording.label_x),
            (Some(14.0), Some(42.0), None)
        );

        let paused = layout(&frame(State::Paused, false, ""), 50.0, 1.0);
        assert_eq!(paused.width, 132);
        assert_eq!(
            (paused.glyph_x, paused.meter_x, paused.label_x),
            (None, None, Some(41.0))
        );

        let cleaning = layout(&frame(State::Cleaning, true, ""), 70.0, 2.0);
        assert_eq!(
            (cleaning.width, cleaning.height),
            (2 * (14 + 18 + 10 + 81 + 10 + 14) + 70, 80)
        );
        assert!(cleaning.glyph_x < cleaning.meter_x && cleaning.meter_x < cleaning.label_x);

        let long = layout(&frame(State::Failure, false, "x"), 900.0, 1.0);
        assert_eq!(long.width, 280);
        assert_eq!(
            label_room(&frame(State::Failure, false, "x"), 1.0),
            280.0 - 28.0 - 28.0
        );
        assert_eq!(
            label_room(&frame(State::Cleaning, false, ""), 2.0),
            2.0 * (280.0 - 28.0 - 28.0 - 91.0)
        );
    }

    #[test]
    fn the_pill_goes_above_the_taskbar_of_its_own_display_or_where_it_was_put() {
        assert_eq!(
            origin(&work(), None, 137, 40, 1.0),
            (1920 + (1920 - 137) / 2 + 1, 1040 - 80 - 40)
        );
        assert_eq!(
            origin(&work(), None, 274, 80, 2.0),
            (1920 + (1920 - 274) / 2, 1040 - 160 - 80)
        );
        assert_eq!(
            origin(&work(), Some((0.5, 0.5)), 100, 40, 1.0),
            (1920 + 960 - 50, 520 - 20)
        );
        assert_eq!(origin(&work(), Some((0.0, 0.0)), 100, 40, 1.0), (1920, 0));
        assert_eq!(
            origin(&work(), Some((1.0, 1.0)), 100, 40, 1.0),
            (3840 - 100, 1040 - 40)
        );
        assert_eq!(
            origin(&work(), Some((0.5, 1.0)), 100, 40, 1.0),
            (1920 + 960 - 50, 1040 - 40)
        );
    }

    #[test]
    fn a_voice_attacks_at_once_decays_slowly_and_goes_grey_after_two_silent_seconds() {
        let mut bars = Bars::default();
        bars.advance(Meter::Voice, 1.0, 33.0);
        assert_eq!(bars.heights[4], 1.0);
        assert!((bars.heights[0] - 0.45).abs() < 1e-6);
        bars.advance(Meter::Voice, 0.0, 50.0);
        assert!((bars.heights[4] - 0.75).abs() < 1e-6);
        assert!(!bars.silent());
        for _ in 0..40 {
            bars.advance(Meter::Voice, 0.0, 50.0);
        }
        assert_eq!(bars.heights[4], 0.0);
        assert!(bars.silent());
        bars.advance(Meter::Voice, 1.0, 33.0);
        assert!(!bars.silent());
    }

    #[test]
    fn waiting_sweeps_across_the_bars() {
        let mut bars = Bars::default();
        bars.advance(Meter::Indeterminate, 0.0, 33.0);
        let first = bars.heights;
        bars.advance(Meter::Indeterminate, 0.0, 300.0);
        assert_ne!(first, bars.heights);
        assert!(bars.heights.iter().all(|h| (0.0..=1.0).contains(h)));
        assert!(bars.heights.iter().any(|h| *h > 0.5) && bars.heights.contains(&0.0));
        assert!(!bars.silent());
    }

    #[test]
    fn every_state_paints_a_capsule_and_the_failure_label_is_cut_to_fit() {
        for (state, cleanup, detail) in [
            (State::Recording, false, ""),
            (State::Transcribing, true, ""),
            (State::Cleaning, true, ""),
            (State::Cancelled, false, ""),
            (State::Paused, false, ""),
            (
                State::Failure,
                false,
                "An insertion failure whose explanation runs on for far too long to fit",
            ),
        ] {
            let frame = frame(state, cleanup, detail);
            let scale = 1.5;
            let label = (!frame.label.is_empty()).then(|| unsafe {
                rendered(
                    &frame.label,
                    label_room(&frame, scale),
                    scale,
                    frame.label_style != LabelStyle::Muted,
                )
            });
            if let Some(label) = &label {
                assert!(label.width as f32 <= label_room(&frame, scale) + 1.0, "{state:?}");
                assert!(
                    label.coverage.iter().any(|c| *c > 128),
                    "{state:?}: the label has ink"
                );
            }
            let plan = layout(
                &frame,
                label.as_ref().map(|l| l.width as f32).unwrap_or(0.0),
                scale,
            );
            let mut bars = Bars::default();
            if let Some(mode) = frame.meter {
                bars.advance(mode, 0.2, 33.0);
            }
            let pixels = painted(&frame, &bars, label.as_ref(), &plan, scale, &DARK);
            assert_eq!(pixels.len(), (plan.width * plan.height * 4) as usize);
            let alpha_at = |x: i32, y: i32| pixels[((y * plan.width + x) * 4 + 3) as usize];
            assert_eq!(alpha_at(0, 0), 0, "{state:?}");
            assert_eq!(alpha_at(plan.width - 1, plan.height - 1), 0);
            assert!(alpha_at(plan.width / 2, 2) > 240);
            assert!(
                pixels.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])),
                "premultiplied"
            );
        }
    }
}
