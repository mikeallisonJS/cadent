//! What Cadent shows on Windows, drawn through the OS with no toolkit: the
//! notification-area icon with its menu, and the overlay pill.
//!
//! One thread owns both. It has a hidden window for the icon's messages and a
//! layered, click-through, never-activated window for the pill.

use super::wide;
use crate::platform::{Pill, PillState};
use crate::tray::{Command, Silhouette, View};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetSysColor,
    ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    COLOR_WINDOWTEXT, DIB_RGB_COLORS, HBITMAP,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, HICON, HWND_TOPMOST,
    ICONINFO, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, SM_CXSMICON, SPI_GETHIGHCONTRAST, SPI_GETWORKAREA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, ULW_ALPHA, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ENDSESSION, WM_NULL, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW_TRAY: u32 = WM_APP + 2;
const WM_VIEW_CHANGED: u32 = WM_APP + 3;
const WM_HIDE_TRAY: u32 = WM_APP + 4;
const WM_PILL: u32 = WM_APP + 5;

/// What version 4 of the icon protocol sends for a click or Enter on the
/// icon; a right click or the menu key arrives as `WM_CONTEXTMENU`.
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;

const TRAY_ID: u32 = 1;
const MENU_PAUSE: usize = 1;
const MENU_QUIT: usize = 2;

const PERSONALIZE_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// The colour the mark is painted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Ink {
    pub const BLACK: Ink = Ink {
        red: 0,
        green: 0,
        blue: 0,
    };
    pub const WHITE: Ink = Ink {
        red: 0xFF,
        green: 0xFF,
        blue: 0xFF,
    };

    /// A `COLORREF` is `0x00BBGGRR`.
    pub fn from_colorref(colour: u32) -> Ink {
        Ink {
            red: colour as u8,
            green: (colour >> 8) as u8,
            blue: (colour >> 16) as u8,
        }
    }
}

fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        dwFlags: 0,
        lpszDefaultScheme: std::ptr::null_mut(),
    };
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, &mut info as *mut _ as *mut _, 0) };
    ok != 0 && info.dwFlags & HCF_HIGHCONTRASTON != 0
}

fn taskbar_is_light() -> bool {
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(PERSONALIZE_KEY).as_ptr(),
            wide("SystemUsesLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut _ as *mut _,
            &mut size,
        )
    };
    status == 0 && value != 0
}

/// Black on a light taskbar and white on a dark one, read from the taskbar's
/// own colour mode and not the apps'. Under a contrast theme neither is safe,
/// so the ink is whatever that theme writes text in (ADR 0006).
pub fn tray_ink() -> Ink {
    if high_contrast() {
        return Ink::from_colorref(unsafe { GetSysColor(COLOR_WINDOWTEXT) });
    }
    if taskbar_is_light() {
        Ink::BLACK
    } else {
        Ink::WHITE
    }
}

/// The smallest raster that fills `wanted` pixels, or the largest there is.
fn raster_for(rasters: &[Silhouette], wanted: u32) -> Option<&Silhouette> {
    rasters
        .iter()
        .find(|mark| mark.width >= wanted)
        .or(rasters.last())
}

/// A silhouette as the top-down BGRA pixels of an icon: the ink at every
/// pixel, with the mark's coverage as alpha.
fn icon_pixels(mark: &Silhouette, ink: Ink) -> Vec<u8> {
    mark.alpha
        .iter()
        .flat_map(|alpha| [ink.blue, ink.green, ink.red, *alpha])
        .collect()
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

/// A 32-bit bitmap holding `pixels`, top row first.
unsafe fn bitmap_of(width: i32, height: i32, pixels: &[u8]) -> HBITMAP {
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
    if !bitmap.is_null() && !bits.is_null() {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
    }
    bitmap
}

pub(crate) fn icon_of(mark: &Silhouette, ink: Ink) -> HICON {
    let (width, height) = (mark.width as i32, mark.height as i32);
    unsafe {
        let colour = bitmap_of(width, height, &icon_pixels(mark, ink));
        let mask = CreateBitmap(width, height, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: colour,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(colour);
        DeleteObject(mask);
        icon
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rgba {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

const PILL_BODY: Rgba = Rgba {
    red: 0.11,
    green: 0.11,
    blue: 0.13,
    alpha: 0.92,
};
const PILL_RECORDING: Rgba = Rgba {
    red: 0.90,
    green: 0.29,
    blue: 0.29,
    alpha: 1.0,
};
const PILL_WORKING: Rgba = Rgba {
    red: 0.72,
    green: 0.72,
    blue: 0.76,
    alpha: 1.0,
};

const PILL_WIDTH: f32 = 72.0;
const PILL_HEIGHT: f32 = 28.0;
const PILL_ABOVE_TASKBAR: f32 = 24.0;

/// How much of a pixel centred `distance` from an edge lies inside it.
fn coverage(distance_inside: f32) -> f32 {
    (distance_inside + 0.5).clamp(0.0, 1.0)
}

fn over(below: Rgba, above: Rgba, amount: f32) -> Rgba {
    let a = above.alpha * amount;
    Rgba {
        red: above.red * a + below.red * (1.0 - a),
        green: above.green * a + below.green * (1.0 - a),
        blue: above.blue * a + below.blue * (1.0 - a),
        alpha: a + below.alpha * (1.0 - a),
    }
}

/// The pill as premultiplied BGRA, top row first: a dark capsule holding one
/// red dot while recording, and three grey ones while the text is on its way.
/// Shape says which, as it does in the tray.
pub(crate) fn pill_pixels(width: u32, height: u32, state: PillState) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let radius = h / 2.0;
    let dots: Vec<(f32, f32, Rgba)> = match state {
        PillState::Hidden => Vec::new(),
        PillState::Recording => vec![(w / 2.0, h * 0.21, PILL_RECORDING)],
        PillState::Working => [-1.0, 0.0, 1.0]
            .iter()
            .map(|step| (w / 2.0 + step * h * 0.36, h * 0.11, PILL_WORKING))
            .collect(),
    };
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        for column in 0..width {
            let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
            let nearest = x.clamp(radius, (w - radius).max(radius));
            let from_spine = ((x - nearest).powi(2) + (y - radius).powi(2)).sqrt();
            let body = coverage(radius - from_spine);
            let mut colour = Rgba {
                red: PILL_BODY.red * PILL_BODY.alpha,
                green: PILL_BODY.green * PILL_BODY.alpha,
                blue: PILL_BODY.blue * PILL_BODY.alpha,
                alpha: PILL_BODY.alpha,
            };
            for (cx, dot_radius, dot) in &dots {
                let from_centre = ((x - cx).powi(2) + (y - radius).powi(2)).sqrt();
                colour = over(colour, *dot, coverage(dot_radius - from_centre));
            }
            for channel in [colour.blue, colour.green, colour.red, colour.alpha] {
                pixels.push((channel * body * 255.0).round() as u8);
            }
        }
    }
    pixels
}

struct Shell {
    window: isize,
    taskbar_created: u32,
}

#[derive(Default)]
struct Shown {
    view: Option<View>,
    commands: Option<Sender<Command>>,
    icon: isize,
    pill: isize,
}

static SHELL: OnceLock<Result<Shell, String>> = OnceLock::new();
static SHOWN: Mutex<Shown> = Mutex::new(Shown {
    view: None,
    commands: None,
    icon: 0,
    pill: 0,
});

fn send_command(command: Command) {
    if let Some(commands) = &SHOWN.lock().unwrap().commands {
        let _ = commands.send(command);
    }
}

fn tooltip(status: &str) -> [u16; 128] {
    let mut tip = [0u16; 128];
    for (slot, unit) in tip
        .iter_mut()
        .take(127)
        .zip(format!("Cadent: {status}").encode_utf16())
    {
        *slot = unit;
    }
    tip
}

fn notify_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: TRAY_ID,
        ..unsafe { std::mem::zeroed() }
    }
}

/// Add the icon, or bring an existing one up to date with the view.
unsafe fn draw_tray(window: HWND, add: bool) {
    let mut shown = SHOWN.lock().unwrap();
    let Some(view) = shown.view.clone() else {
        return;
    };
    let rasters = view.mark.silhouettes();
    let wanted = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
    let Some(mark) = raster_for(&rasters, wanted) else {
        return;
    };
    let icon = icon_of(mark, tray_ink());
    let mut data = notify_data(window);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    data.szTip = tooltip(&view.status);
    if add {
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            crate::warn!("tray: the notification area did not take the icon");
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    } else {
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
    let previous = std::mem::replace(&mut shown.icon, icon as isize);
    if previous != 0 {
        DestroyIcon(previous as HICON);
    }
}

unsafe fn remove_tray(window: HWND) {
    let mut shown = SHOWN.lock().unwrap();
    if shown.view.take().is_some() {
        Shell_NotifyIconW(NIM_DELETE, &notify_data(window));
    }
    if shown.icon != 0 {
        DestroyIcon(shown.icon as HICON);
        shown.icon = 0;
    }
}

unsafe fn show_menu(window: HWND) {
    let Some(view) = SHOWN.lock().unwrap().view.clone() else {
        return;
    };
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&view.status).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_PAUSE, wide(view.pause_label()).as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_QUIT, wide("Quit Cadent").as_ptr());
    let mut cursor = POINT { x: 0, y: 0 };
    GetCursorPos(&mut cursor);
    SetForegroundWindow(window);
    let chosen = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        cursor.x,
        cursor.y,
        0,
        window,
        std::ptr::null(),
    );
    PostMessageW(window, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match chosen as usize {
        MENU_PAUSE => send_command(Command::TogglePause),
        MENU_QUIT => send_command(Command::Quit),
        _ => {}
    }
}

unsafe fn pill_window() -> HWND {
    let mut shown = SHOWN.lock().unwrap();
    if shown.pill == 0 {
        shown.pill = CreateWindowExW(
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
        ) as isize;
        if shown.pill == 0 {
            crate::warn!("no overlay pill: {}", std::io::Error::last_os_error());
        }
    }
    shown.pill as HWND
}

/// Paint the pill for a state and put it centred above the taskbar of the
/// primary display, without taking focus; or take it off the screen.
unsafe fn draw_pill(state: PillState) {
    let window = pill_window();
    if window.is_null() {
        return;
    }
    if state == PillState::Hidden {
        ShowWindow(window, SW_HIDE);
        return;
    }
    let scale = GetDpiForSystem().max(96) as f32 / 96.0;
    let (width, height) = ((PILL_WIDTH * scale) as i32, (PILL_HEIGHT * scale) as i32);
    let mut area = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as *mut _, 0);
    let origin = POINT {
        x: area.left + (area.right - area.left - width) / 2,
        y: area.bottom - height - (PILL_ABOVE_TASKBAR * scale) as i32,
    };
    let screen = GetDC(std::ptr::null_mut());
    let memory = CreateCompatibleDC(screen);
    let bitmap = bitmap_of(width, height, &pill_pixels(width as u32, height as u32, state));
    let previous = SelectObject(memory, bitmap);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        window,
        screen,
        &origin,
        &SIZE {
            cx: width,
            cy: height,
        },
        memory,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    );
    SelectObject(memory, previous);
    DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(std::ptr::null_mut(), screen);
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

fn pill_state(code: WPARAM) -> PillState {
    match code {
        1 => PillState::Recording,
        2 => PillState::Working,
        _ => PillState::Hidden,
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = SHELL
        .get()
        .and_then(|shell| shell.as_ref().ok())
        .map(|shell| shell.taskbar_created);
    match message {
        WM_TRAY => match lparam as u32 & 0xFFFF {
            NIN_SELECT | NIN_KEYSELECT => send_command(Command::TogglePause),
            WM_CONTEXTMENU => show_menu(window),
            _ => {}
        },
        WM_SHOW_TRAY => draw_tray(window, true),
        WM_VIEW_CHANGED | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DPICHANGED
        | WM_DISPLAYCHANGE => draw_tray(window, false),
        WM_HIDE_TRAY => remove_tray(window),
        WM_PILL => draw_pill(pill_state(wparam)),
        WM_CLOSE | WM_ENDSESSION => send_command(Command::Quit),
        _ if Some(message) == taskbar_created => draw_tray(window, true),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

const SHELL_CLASS: &str = "CadentShell";
const PILL_CLASS: &str = "CadentPill";

unsafe fn register(class: &str, handler: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    let name = wide(class);
    let definition = WNDCLASSW {
        lpfnWndProc: Some(handler),
        hInstance: GetModuleHandleW(std::ptr::null()),
        lpszClassName: name.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&definition);
}

unsafe fn run(started: Sender<Result<Shell, String>>) {
    register(SHELL_CLASS, on_message);
    register(PILL_CLASS, DefWindowProcW);
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        wide(SHELL_CLASS).as_ptr(),
        wide("Cadent").as_ptr(),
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
    if window.is_null() {
        let _ = started.send(Err(format!(
            "CreateWindowExW failed: {}",
            std::io::Error::last_os_error()
        )));
        return;
    }
    let _ = started.send(Ok(Shell {
        window: window as isize,
        taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
    }));
    let mut message: MSG = std::mem::zeroed();
    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

/// The hidden window, with its thread started on first use.
fn window() -> Option<HWND> {
    let shell = SHELL.get_or_init(|| {
        let (started, outcome) = channel();
        std::thread::Builder::new()
            .name("cadent-shell".into())
            .spawn(move || unsafe { run(started) })
            .map_err(|e| e.to_string())?;
        outcome
            .recv()
            .unwrap_or_else(|_| Err("the shell thread ended".into()))
    });
    match shell {
        Ok(shell) => Some(shell.window as HWND),
        Err(e) => {
            crate::warn!("no tray and no overlay: {e}");
            None
        }
    }
}

pub(crate) fn show_tray(view: View, commands: Sender<Command>) -> bool {
    let Some(window) = window() else {
        return false;
    };
    {
        let mut shown = SHOWN.lock().unwrap();
        shown.view = Some(view);
        shown.commands = Some(commands);
    }
    unsafe { PostMessageW(window, WM_SHOW_TRAY, 0, 0) };
    true
}

pub(crate) fn change_view(change: impl FnOnce(&mut View)) {
    let Some(window) = window() else {
        return;
    };
    if let Some(view) = SHOWN.lock().unwrap().view.as_mut() {
        change(view);
    }
    unsafe { PostMessageW(window, WM_VIEW_CHANGED, 0, 0) };
}

/// Take the icon out of the notification area before this returns, so that a
/// process on its way out leaves no dead icon behind.
pub(crate) fn hide_tray() {
    if let Some(window) = window() {
        unsafe { SendMessageW(window, WM_HIDE_TRAY, 0, 0) };
    }
}

pub struct Win32Pill;

impl Pill for Win32Pill {
    fn show(&self, state: PillState) {
        let code = match state {
            PillState::Hidden => 0,
            PillState::Recording => 1,
            PillState::Working => 2,
        };
        if let Some(window) = window() {
            unsafe { PostMessageW(window, WM_PILL, code, 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::Mark;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL};

    #[test]
    fn a_colorref_is_blue_green_red() {
        assert_eq!(
            Ink::from_colorref(0x0033_2211),
            Ink {
                red: 0x11,
                green: 0x22,
                blue: 0x33
            }
        );
    }

    #[test]
    fn the_notification_area_gets_the_raster_that_fits() {
        let rasters = Mark::Ready.silhouettes();
        for (wanted, got) in [(16, 16), (20, 20), (24, 24), (28, 32), (40, 48), (64, 48)] {
            assert_eq!(raster_for(&rasters, wanted).unwrap().width, got, "{wanted}");
        }
    }

    #[test]
    fn the_icon_carries_the_ink_at_the_marks_coverage() {
        let rasters = Mark::Paused.silhouettes();
        let mark = raster_for(&rasters, 16).unwrap();
        let pixels = icon_pixels(mark, Ink::from_colorref(0x0033_2211));
        assert_eq!(pixels.len(), 16 * 16 * 4);
        for (pixel, alpha) in pixels.chunks_exact(4).zip(&mark.alpha) {
            assert_eq!(pixel, [0x33, 0x22, 0x11, *alpha]);
        }
    }

    /// Draws each real icon onto black and onto white, and reads the result
    /// back: white ink must light a black surface where the mark has ink and
    /// leave it alone where the mark has holes, and black ink the reverse.
    #[test]
    fn windows_draws_the_icon_as_the_mark_in_its_ink() {
        for (ink, surface, inked) in [(Ink::WHITE, 0x00u8, 0xFFu8), (Ink::BLACK, 0xFF, 0x00)] {
            for mark_kind in [Mark::Ready, Mark::Paused, Mark::Attention] {
                let rasters = mark_kind.silhouettes();
                let mark = raster_for(&rasters, 32).unwrap();
                let size = mark.width as i32;
                unsafe {
                    let icon = icon_of(mark, ink);
                    assert!(!icon.is_null());
                    let info = top_down_32(size, size);
                    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
                    let screen = GetDC(std::ptr::null_mut());
                    let memory = CreateCompatibleDC(screen);
                    let target = CreateDIBSection(
                        std::ptr::null_mut(),
                        &info,
                        DIB_RGB_COLORS,
                        &mut bits,
                        std::ptr::null_mut(),
                        0,
                    );
                    let length = (size * size * 4) as usize;
                    std::ptr::write_bytes(bits as *mut u8, surface, length);
                    let previous = SelectObject(memory, target);
                    assert_ne!(
                        DrawIconEx(memory, 0, 0, icon, size, size, 0, std::ptr::null_mut(), DI_NORMAL),
                        0
                    );
                    let drawn = std::slice::from_raw_parts(bits as *const u8, length).to_vec();
                    SelectObject(memory, previous);
                    DeleteObject(target);
                    DeleteDC(memory);
                    ReleaseDC(std::ptr::null_mut(), screen);
                    DestroyIcon(icon);
                    for (pixel, alpha) in drawn.chunks_exact(4).zip(&mark.alpha) {
                        let expected =
                            (surface as i32 * (255 - *alpha as i32) + inked as i32 * *alpha as i32) / 255;
                        assert!(
                            (pixel[1] as i32 - expected).abs() <= 2,
                            "green {} where {expected} was expected at coverage {alpha}",
                            pixel[1]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_pill_is_a_capsule_with_clear_corners() {
        let (w, h) = (144u32, 56u32);
        let at = |pixels: &[u8], x: u32, y: u32| -> [u8; 4] {
            let i = ((y * w + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        for state in [PillState::Recording, PillState::Working] {
            let pixels = pill_pixels(w, h, state);
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            assert_eq!(at(&pixels, 0, 0)[3], 0);
            assert_eq!(at(&pixels, w - 1, h - 1)[3], 0);
            assert!(at(&pixels, w / 4, h / 2)[3] > 200);
            for pixel in pixels.chunks_exact(4) {
                assert!(pixel[..3].iter().all(|c| *c <= pixel[3]), "premultiplied");
            }
        }
    }

    #[test]
    fn shape_tells_recording_from_working() {
        let (w, h) = (144u32, 56u32);
        let red_at = |pixels: &[u8], x: u32| pixels[((h / 2 * w + x) * 4 + 2) as usize];
        let recording = pill_pixels(w, h, PillState::Recording);
        let working = pill_pixels(w, h, PillState::Working);
        assert!(red_at(&recording, w / 2) > 200);
        assert!(red_at(&recording, w / 2 + 20) < 60);
        assert!(red_at(&working, w / 2) > 150);
        assert!(red_at(&working, w / 2 + 20) > 150);
        assert!(red_at(&working, w / 2 + 10) < 60);
    }
}
