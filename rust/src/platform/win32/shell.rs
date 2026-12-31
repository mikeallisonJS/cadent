//! What Cadent shows on Windows, drawn through the OS with no toolkit: the
//! notification-area icon with its menu and its notifications, and the
//! overlay pill.
//!
//! One thread owns all of it. It has a hidden window for the icon's messages
//! and a layered, click-through, never-activated window for the pill.

use super::overlay::{Overlay, FRAME_MS, PILL_CLASS};
use super::wide;
use crate::audio::Level;
use crate::pill::Frame;
use crate::platform::{Pill, PillState};
use crate::tray::{Command, Silhouette, Tone, View};
use std::cell::RefCell;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetSysColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    COLOR_WINDOWTEXT, DIB_RGB_COLORS, HBITMAP,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, KillTimer, PostMessageW,
    RegisterClassW, RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetTimer,
    SystemParametersInfoW, TrackPopupMenu, TranslateMessage, HICON, ICONINFO, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSG, SM_CXSMICON, SPI_GETHIGHCONTRAST, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
    WM_NULL, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW_TRAY: u32 = WM_APP + 2;
const WM_VIEW_CHANGED: u32 = WM_APP + 3;
const WM_HIDE_TRAY: u32 = WM_APP + 4;
const WM_PILL: u32 = WM_APP + 5;
const WM_NOTICE: u32 = WM_APP + 6;

const PILL_TIMER: usize = 1;

/// What version 4 of the icon protocol sends for a click or Enter on the
/// icon; a right click or the menu key arrives as `WM_CONTEXTMENU`.
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;

const TRAY_ID: u32 = 1;
const MENU_PAUSE: usize = 1;
const MENU_QUIT: usize = 2;
const MENU_CLEANUP: usize = 3;
const MENU_AUTOSTART: usize = 4;
const MENU_CANCEL_DOWNLOAD: usize = 5;
const MENU_SETTINGS: usize = 6;
const MENU_HISTORY: usize = 7;
const MENU_SETUP: usize = 8;
const MENU_ABOUT: usize = 9;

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

fn personalize_flag(name: &str) -> bool {
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(PERSONALIZE_KEY).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut _ as *mut _,
            &mut size,
        )
    };
    status == 0 && value != 0
}

/// Whether apps, as opposed to the taskbar, are in light mode.
pub fn apps_are_light() -> bool {
    personalize_flag("AppsUseLightTheme")
}

/// Black on a light taskbar and white on a dark one. Under a contrast theme
/// neither is safe, so the ink is whatever that theme writes text in.
pub fn ink_for(contrast_text: Option<Ink>, taskbar_is_light: bool) -> Ink {
    match (contrast_text, taskbar_is_light) {
        (Some(text), _) => text,
        (None, true) => Ink::BLACK,
        (None, false) => Ink::WHITE,
    }
}

/// The ink for the tray now, read from the taskbar's own colour mode and not
/// the apps' (ADR 0006). The shell thread asks again every time Windows
/// announces that a setting, a theme or a system colour changed.
pub fn tray_ink() -> Ink {
    let contrast_text = high_contrast().then(|| Ink::from_colorref(unsafe { GetSysColor(COLOR_WINDOWTEXT) }));
    ink_for(contrast_text, personalize_flag("SystemUsesLightTheme"))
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

struct Shell {
    window: isize,
    taskbar_created: u32,
}

struct Notice {
    title: String,
    body: String,
    tone: Tone,
}

struct Shown {
    view: Option<View>,
    commands: Option<Sender<Command>>,
    icon: isize,
    ink: Option<Ink>,
    frames: Vec<Frame>,
    notices: Vec<Notice>,
    anchor: Option<(f64, f64)>,
    level: Option<Level>,
    light: bool,
}

static SHELL: OnceLock<Result<Shell, String>> = OnceLock::new();
static SHOWN: Mutex<Shown> = Mutex::new(Shown {
    view: None,
    commands: None,
    icon: 0,
    ink: None,
    frames: Vec::new(),
    notices: Vec::new(),
    anchor: None,
    level: None,
    light: false,
});

thread_local! {
    static OVERLAY: RefCell<Overlay> = RefCell::new(Overlay::new());
}

fn send_command(command: Command) {
    if let Some(commands) = &SHOWN.lock().unwrap().commands {
        let _ = commands.send(command);
    }
}

/// `text` in a fixed buffer of UTF-16 units, cut to fit with its terminator.
fn fixed<const N: usize>(text: &str) -> [u16; N] {
    let mut buffer = [0u16; N];
    for (slot, unit) in buffer.iter_mut().take(N - 1).zip(text.encode_utf16()) {
        *slot = unit;
    }
    buffer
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
    let ink = tray_ink();
    if shown.ink.replace(ink).is_some_and(|before| before != ink) {
        crate::info!("tray: the taskbar's ink is now {ink:?}");
    }
    let icon = icon_of(mark, ink);
    let mut data = notify_data(window);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    data.szTip = fixed(&view.tooltip);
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

/// A balloon from the tray icon, which Windows 10 and 11 show as a toast.
unsafe fn show_notices(window: HWND) {
    let notices = std::mem::take(&mut SHOWN.lock().unwrap().notices);
    for notice in notices {
        let mut data = notify_data(window);
        data.uFlags = NIF_INFO;
        data.szInfoTitle = fixed(&notice.title);
        data.szInfo = fixed(&notice.body);
        data.dwInfoFlags = match notice.tone {
            Tone::Information => NIIF_INFO,
            Tone::Warning => NIIF_WARNING,
        };
        if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            crate::warn!("tray: Windows did not take the notification {:?}", notice.title);
        }
    }
}

/// The menu, in today's order: the status line, "Finish setup…" while the
/// wizard is owed, cleanup and pause as ticks, the two windows, run at
/// login, and quit.
pub(crate) fn menu_items(view: &View) -> Vec<(usize, String, bool)> {
    let mut items = vec![(0, view.status.clone(), false), (0, String::new(), false)];
    if view.setup_owed {
        items.push((MENU_SETUP, "Finish setup…".to_string(), false));
    }
    items.push((
        MENU_CLEANUP,
        "Clean up transcripts (AI)".to_string(),
        view.cleanup,
    ));
    items.push((MENU_PAUSE, "Pause dictation".to_string(), view.paused));
    if view.downloading {
        items.push((MENU_CANCEL_DOWNLOAD, "Cancel download".to_string(), false));
    }
    items.push((0, String::new(), false));
    items.push((MENU_SETTINGS, "Settings…".to_string(), false));
    items.push((MENU_HISTORY, "History…".to_string(), false));
    items.push((MENU_ABOUT, "About Cadent…".to_string(), false));
    if let Some((label, enabled)) = view.autostart {
        items.push((0, String::new(), false));
        items.push((MENU_AUTOSTART, label.to_string(), enabled));
    }
    items.push((0, String::new(), false));
    items.push((MENU_QUIT, "Quit".to_string(), false));
    items
}

unsafe fn show_menu(window: HWND) {
    let Some(view) = SHOWN.lock().unwrap().view.clone() else {
        return;
    };
    let menu = CreatePopupMenu();
    for (index, (id, label, ticked)) in menu_items(&view).into_iter().enumerate() {
        let flags = match (label.is_empty(), index) {
            (_, 0) => MF_STRING | MF_GRAYED,
            (true, _) => MF_SEPARATOR,
            (false, _) if ticked => MF_STRING | MF_CHECKED,
            _ => MF_STRING,
        };
        AppendMenuW(menu, flags, id, wide(&label).as_ptr());
    }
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
        MENU_CLEANUP => send_command(Command::ToggleCleanup),
        MENU_AUTOSTART => send_command(Command::ToggleAutostart),
        MENU_CANCEL_DOWNLOAD => send_command(Command::CancelDownload),
        MENU_SETTINGS => send_command(Command::OpenSettings),
        MENU_HISTORY => send_command(Command::OpenHistory),
        MENU_ABOUT => {
            super::testing::raise(std::process::id(), "about");
        }
        MENU_SETUP => send_command(Command::RunSetup),
        MENU_QUIT => send_command(Command::Quit),
        _ => {}
    }
}

/// Draw the frames asked for since the last time, and keep the meter's timer
/// running for exactly as long as there is a meter to move.
unsafe fn draw_pill(window: HWND) {
    let (frames, anchor, level, light) = {
        let mut shown = SHOWN.lock().unwrap();
        (
            std::mem::take(&mut shown.frames),
            shown.anchor,
            shown.level.clone(),
            shown.light,
        )
    };
    OVERLAY.with_borrow_mut(|overlay| {
        overlay.anchor = anchor;
        overlay.level = level;
        overlay.light = light;
        for frame in frames {
            overlay.show(frame);
        }
        if overlay.animated() {
            SetTimer(window, PILL_TIMER, FRAME_MS, None);
        } else {
            KillTimer(window, PILL_TIMER);
        }
    });
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = SHELL
        .get()
        .and_then(|shell| shell.as_ref().ok())
        .map(|shell| shell.taskbar_created);
    match message {
        WM_TRAY => match lparam as u32 & 0xFFFF {
            NIN_SELECT | NIN_KEYSELECT => send_command(Command::TogglePause),
            NIN_BALLOONUSERCLICK => {
                super::testing::raise(std::process::id(), "notice");
            }
            WM_CONTEXTMENU => show_menu(window),
            _ => {}
        },
        WM_SHOW_TRAY => draw_tray(window, true),
        WM_VIEW_CHANGED | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DPICHANGED
        | WM_DISPLAYCHANGE => draw_tray(window, false),
        WM_HIDE_TRAY => remove_tray(window),
        WM_PILL => draw_pill(window),
        WM_TIMER if wparam == PILL_TIMER => OVERLAY.with_borrow_mut(|overlay| {
            overlay.tick();
            if !overlay.animated() {
                KillTimer(window, PILL_TIMER);
            }
        }),
        WM_NOTICE => show_notices(window),
        WM_CLOSE | WM_ENDSESSION => send_command(Command::Quit),
        _ if Some(message) == taskbar_created => draw_tray(window, true),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

const SHELL_CLASS: &str = "CadentShell";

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

/// Show a notification from the tray icon. With `CADENT_NO_TOASTS` set the
/// words go to the log and nothing reaches the screen.
pub(crate) fn notify(title: &str, body: &str, tone: Tone) {
    crate::info!("notice ({tone:?}): {title}: {body}");
    if std::env::var_os("CADENT_NO_TOASTS").is_some() {
        return;
    }
    let Some(window) = window() else {
        return;
    };
    SHOWN.lock().unwrap().notices.push(Notice {
        title: title.to_string(),
        body: body.to_string(),
        tone,
    });
    unsafe { PostMessageW(window, WM_NOTICE, 0, 0) };
}

pub struct Win32Pill;

impl Win32Pill {
    fn refresh(change: impl FnOnce(&mut Shown)) {
        let Some(window) = window() else {
            return;
        };
        change(&mut SHOWN.lock().unwrap());
        unsafe { PostMessageW(window, WM_PILL, 0, 0) };
    }
}

impl Pill for Win32Pill {
    fn show(&self, state: PillState) {
        let state = match state {
            PillState::Hidden => crate::pill::State::Hidden,
            PillState::Recording => crate::pill::State::Recording,
            PillState::Working => crate::pill::State::Transcribing,
        };
        self.show_frame(&crate::pill::frame(state, false, ""));
    }

    fn show_frame(&self, frame: &Frame) {
        let frame = frame.clone();
        Win32Pill::refresh(|shown| shown.frames.push(frame));
    }

    fn set_level(&self, level: Level) {
        Win32Pill::refresh(|shown| shown.level = Some(level));
    }

    fn place(&self, anchor: Option<(f64, f64)>) {
        Win32Pill::refresh(|shown| shown.anchor = anchor);
    }

    fn set_theme(&self, theme: &str) {
        let light = match theme {
            "light" => true,
            "dark" => false,
            _ => apps_are_light(),
        };
        Win32Pill::refresh(|shown| shown.light = light);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::Mark;
    use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, GetDC, ReleaseDC, SelectObject};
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
    fn the_ink_follows_the_taskbar_and_a_contrast_theme_overrides_it() {
        let yellow = Ink::from_colorref(0x0000_FFFF);
        assert_eq!(ink_for(None, true), Ink::BLACK);
        assert_eq!(ink_for(None, false), Ink::WHITE);
        assert_eq!(ink_for(Some(yellow), true), yellow);
        assert_eq!(ink_for(Some(yellow), false), yellow);
        let now = tray_ink();
        assert!(high_contrast() || now == Ink::BLACK || now == Ink::WHITE);
    }

    #[test]
    fn the_menu_keeps_todays_order_and_ticks_what_is_on() {
        let mut view = View::starting();
        view.status = "Cadent — ready · cleanup off".into();
        let labels = |view: &View| -> Vec<String> {
            menu_items(view)
                .into_iter()
                .map(
                    |(_, label, ticked)| {
                        if ticked {
                            format!("[x] {label}")
                        } else {
                            label
                        }
                    },
                )
                .collect()
        };
        assert_eq!(
            labels(&view),
            vec![
                "Cadent — ready · cleanup off",
                "",
                "Clean up transcripts (AI)",
                "Pause dictation",
                "",
                "Settings…",
                "History…",
                "About Cadent…",
                "",
                "Quit"
            ]
        );
        view.cleanup = true;
        view.paused = true;
        view.downloading = true;
        view.autostart = Some(("Start with Windows", true));
        view.setup_owed = true;
        assert_eq!(
            labels(&view),
            vec![
                "Cadent — ready · cleanup off",
                "",
                "Finish setup…",
                "[x] Clean up transcripts (AI)",
                "[x] Pause dictation",
                "Cancel download",
                "",
                "Settings…",
                "History…",
                "About Cadent…",
                "",
                "[x] Start with Windows",
                "",
                "Quit"
            ]
        );
        let ids: Vec<usize> = menu_items(&view)
            .into_iter()
            .map(|(id, _, _)| id)
            .filter(|id| *id != 0)
            .collect();
        assert_eq!(
            ids,
            vec![
                MENU_SETUP,
                MENU_CLEANUP,
                MENU_PAUSE,
                MENU_CANCEL_DOWNLOAD,
                MENU_SETTINGS,
                MENU_HISTORY,
                MENU_ABOUT,
                MENU_AUTOSTART,
                MENU_QUIT
            ]
        );
    }

    #[test]
    fn text_is_cut_to_the_buffer_windows_gives_it() {
        let tip: [u16; 8] = fixed("Cadent — paused");
        assert_eq!(String::from_utf16_lossy(&tip[..7]), "Cadent ");
        assert_eq!(tip[7], 0);
        let short: [u16; 8] = fixed("ok");
        assert_eq!(&short[..3], &[111, 107, 0]);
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
}
