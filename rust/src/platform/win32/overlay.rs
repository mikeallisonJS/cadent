//! The pill, drawn to today's measurements: a 40-pixel capsule holding the
//! mode's glyph, a 14-bar meter and a label, in a layered window that takes
//! neither clicks nor focus. `cadent/overlay.py` is the reference; the
//! numbers are its theme tokens.
//!
//! It goes on the display of the window being dictated into, or failing that
//! the one under the pointer, at the place `config.json` names or else above
//! the taskbar. The meter moves at 30 frames a second while the pill is up
//! and nothing runs while it is not. It fades in and out and changes width
//! as today's does (`pill::Motion`), unless "Show animations in Windows" is
//! off, when every change lands at once.

use super::wide;
use crate::audio::Level;
use crate::pill::{Frame, LabelStyle, Meter, Motion, State};
use crate::pilldraw::{self, label_room, layout, painted, Bars, Label, DARK, LIGHT};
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
    CreateWindowExW, GetCursorPos, GetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
    UpdateLayeredWindow, HWND_TOPMOST, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const FONT_PX: f32 = 13.33;

/// The pill's place on a display's work area, as Windows describes one.
fn origin(work: &RECT, anchor: Option<(f64, f64)>, width: i32, height: i32, scale: f32) -> (i32, i32) {
    pilldraw::origin(
        (work.left, work.top, work.right, work.bottom),
        anchor,
        width,
        height,
        scale,
    )
}

pub(crate) const PILL_CLASS: &str = "CadentPill";
pub(crate) const FRAME_MS: u32 = 33;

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

/// "Show animations in Windows", which today's pill follows too.
fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut core::ffi::c_void,
            0,
        )
    };
    asked == 0 || enabled != 0
}

/// The pill's window and everything it is showing.
pub(crate) struct Overlay {
    window: HWND,
    frame: Frame,
    bars: Bars,
    label: Option<Label>,
    placed: Option<Placed>,
    last_tick: Instant,
    motion: Motion,
    /// The pill was told to hide and is fading; `frame` is still what it shows.
    leaving: bool,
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
            motion: Motion::default(),
            leaving: false,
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

    /// Whether the pill has something that moves: a meter, or itself.
    pub(crate) fn animated(&self) -> bool {
        self.leaving || self.motion.moving() || self.frame.meter.is_some()
    }

    unsafe fn gone(&mut self) {
        self.frame = Frame::hidden();
        self.placed = None;
        self.leaving = false;
        ShowWindow(self.window, SW_HIDE);
    }

    /// Show a frame, or hide the pill. The display is chosen when the pill
    /// comes up and kept until it goes, so it does not jump mid-dictation.
    pub(crate) unsafe fn show(&mut self, frame: Frame) {
        let window = self.window();
        if window.is_null() {
            return;
        }
        let animate = animations_enabled();
        if frame.state == State::Hidden {
            if self.frame.state == State::Hidden {
                return;
            }
            self.motion.hide(animate);
            if self.motion.gone() {
                self.gone();
            } else {
                self.leaving = true;
                self.last_tick = Instant::now();
            }
            return;
        }
        self.leaving = false;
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
        let label_width = self.label.as_ref().map(|l| l.width as f32).unwrap_or(0.0);
        let width = layout(&frame, label_width, scale).width as f32;
        self.motion.show(width, frame.state != State::Recording, animate);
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

    /// One frame: of the meter, and of the pill coming, going or changing
    /// width.
    pub(crate) unsafe fn tick(&mut self) {
        let now = Instant::now();
        let elapsed = (now.duration_since(self.last_tick).as_secs_f32() * 1000.0).max(1.0);
        self.last_tick = now;
        let was_moving = self.motion.moving();
        self.motion.advance(elapsed);
        if self.leaving && self.motion.gone() {
            self.gone();
            return;
        }
        match self.frame.meter {
            Some(mode) if !self.leaving => {
                let heard = self.level.as_ref().map(Level::get).unwrap_or(0.0);
                self.bars.advance(mode, heard, elapsed);
            }
            _ if !was_moving => return,
            _ => {}
        }
        self.draw();
    }

    unsafe fn draw(&mut self) {
        let Some(placed) = &self.placed else {
            return;
        };
        let theme = if self.light { &LIGHT } else { &DARK };
        let label_width = self.label.as_ref().map(|l| l.width as f32).unwrap_or(0.0);
        let plan = layout(&self.frame, label_width, placed.scale).at_width(self.motion.width());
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
                SourceConstantAlpha: (self.motion.opacity() * 255.0).round() as u8,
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
