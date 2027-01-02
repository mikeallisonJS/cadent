//! What the bench and the live checks drive the resident process with: named
//! events standing in for the hotkey, a window to dictate into, and a driver
//! that presses a chord. None of it runs unless asked for by name.

use super::focus::process_of;
use super::input::{send, Key};
use super::{wide, Owned};
use crate::keys::{keys_for, vk_for_keysym};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CreateEventW, GetCurrentThreadId, OpenEventW, SetEvent, WaitForMultipleObjects,
    EVENT_MODIFY_STATE, INFINITE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, SetFocus, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetForegroundWindow, GetMessageW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, MoveWindow, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, CW_USEDEFAULT, MSG,
    SW_SHOWNORMAL, WM_COMMAND, WM_DESTROY, WM_SETFOCUS, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Down,
    Up,
    Quit,
    Pause,
    Cleanup,
    Autostart,
    CancelDownload,
    Settings,
    History,
    /// The tray's own "About Cadent…".
    About,
    /// A notification was clicked.
    Notice,
    /// Another copy of Cadent was started.
    Show,
}

const SHOW_EVENT: &str = "Local\\Cadent-rs-show";

const SIGNALS: [(Signal, &str); 11] = [
    (Signal::Quit, "quit"),
    (Signal::Down, "down"),
    (Signal::Up, "up"),
    (Signal::Pause, "pause"),
    (Signal::Cleanup, "cleanup"),
    (Signal::Autostart, "autostart"),
    (Signal::CancelDownload, "cancel-download"),
    (Signal::Settings, "settings"),
    (Signal::History, "history"),
    (Signal::About, "about"),
    (Signal::Notice, "notice"),
];

fn event_name(pid: u32, name: &str) -> Vec<u16> {
    wide(&format!("Local\\cadent-rs-{pid}-{name}"))
}

/// The events of this process: `quit` always, and when the caller wants
/// them, `down` and `up` for the hotkey and one for each thing the tray's
/// menu can ask for.
pub struct Signals {
    events: Vec<(Signal, Owned)>,
}

impl Signals {
    pub fn create(with_hotkey: bool) -> Signals {
        let pid = std::process::id();
        let show = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(SHOW_EVENT).as_ptr()) };
        let events = SIGNALS
            .iter()
            .filter(|(signal, _)| {
                with_hotkey || matches!(signal, Signal::Quit | Signal::About | Signal::Notice)
            })
            .filter_map(|(signal, name)| {
                let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name(pid, name).as_ptr()) };
                Owned::new(event).map(|event| (*signal, event))
            })
            .chain(Owned::new(show).map(|event| (Signal::Show, event)))
            .collect();
        Signals { events }
    }

    /// Block until one is raised. `None` once waiting is no longer possible.
    pub fn wait(&self) -> Option<Signal> {
        let handles: Vec<_> = self.events.iter().map(|(_, event)| event.0).collect();
        if handles.is_empty() {
            return None;
        }
        let fired = unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, INFINITE) };
        let index = fired.wrapping_sub(WAIT_OBJECT_0) as usize;
        self.events.get(index).map(|(signal, _)| *signal)
    }
}

/// Tell the Cadent that holds the single-instance claim to show itself.
pub fn raise_show() -> bool {
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(SHOW_EVENT).as_ptr()) };
    Owned::new(event).is_some_and(|event| unsafe { SetEvent(event.0) } != 0)
}

/// `cadent signal <pid> <name>`
pub fn raise(pid: u32, name: &str) -> i32 {
    if !SIGNALS.iter().any(|(_, known)| *known == name) {
        eprintln!("cadent: unknown signal {name:?}");
        return 2;
    }
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, event_name(pid, name).as_ptr()) };
    match Owned::new(event) {
        Some(event) => {
            unsafe { SetEvent(event.0) };
            0
        }
        None => {
            eprintln!("cadent: process {pid} is not listening for {name:?}");
            1
        }
    }
}

/// Seconds since anyone last touched the keyboard or the mouse.
pub fn idle_seconds() -> f64 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info) == 0 {
            return 0.0;
        }
        GetTickCount().wrapping_sub(info.dwTime) as f64 / 1000.0
    }
}

fn foreground_pid() -> Option<u32> {
    process_of(unsafe { GetForegroundWindow() })
}

/// `cadent press-keys <combo> <hold-ms> <pid>`: hold a chord as a keyboard
/// would, but only while a window of `pid` has the focus.
pub fn press_keys(combo: &str, hold: Duration, only_into: u32) -> i32 {
    let keysyms = match keys_for(combo) {
        Ok(keysyms) => keysyms,
        Err(e) => {
            eprintln!("cadent: {e}");
            return 2;
        }
    };
    let vks: Vec<u16> = keysyms.iter().filter_map(|k| vk_for_keysym(*k, true)).collect();
    if foreground_pid() != Some(only_into) {
        eprintln!("cadent: process {only_into} does not have the focus; nothing was pressed");
        return 3;
    }
    let downs: Vec<Key> = vks.iter().map(|vk| Key::down(*vk)).collect();
    let ups: Vec<Key> = vks.iter().rev().map(|vk| Key::up(*vk)).collect();
    let taken = send(&downs, 0);
    let refusal = std::io::Error::last_os_error();
    std::thread::sleep(hold);
    send(&ups, 0);
    if taken != downs.len() {
        eprintln!(
            "cadent: the system took {taken} of {} key presses: {refusal}",
            downs.len()
        );
        return 1;
    }
    println!("pressed {combo} for {} ms", hold.as_millis());
    0
}

struct Target {
    log: PathBuf,
    edit: isize,
    restore: isize,
}

static TARGET: OnceLock<Target> = OnceLock::new();

const EN_CHANGE: usize = 0x0300;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const LIFETIME_TIMER: usize = 1;

fn record(line: &str) {
    let Some(target) = TARGET.get() else {
        return;
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target.log)
    {
        let _ = writeln!(file, "{{\"t\": {:.3}, {line}}}", now.as_secs_f64());
    }
}

unsafe fn edit_text(edit: HWND) -> String {
    let length = GetWindowTextLengthW(edit).max(0) as usize;
    let mut text = vec![0u16; length + 1];
    let copied = GetWindowTextW(edit, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&text[..copied])
}

unsafe extern "system" fn on_target_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let edit = TARGET
        .get()
        .map(|t| t.edit as HWND)
        .unwrap_or(std::ptr::null_mut());
    match message {
        WM_SETFOCUS => {
            SetFocus(edit);
        }
        WM_SIZE => {
            let mut client = std::mem::zeroed();
            GetClientRect(window, &mut client);
            MoveWindow(edit, 0, 0, client.right, client.bottom, 1);
        }
        WM_COMMAND if (wparam >> 16) & 0xFFFF == EN_CHANGE => {
            let text = serde_json::to_string(&edit_text(edit)).unwrap_or_default();
            record(&format!("\"text\": {text}"));
        }
        WM_TIMER if wparam == LIFETIME_TIMER => {
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
        }
        WM_DESTROY => {
            let restore = TARGET
                .get()
                .map(|t| t.restore as HWND)
                .unwrap_or(std::ptr::null_mut());
            if GetForegroundWindow() == window && !restore.is_null() {
                SetForegroundWindow(restore);
            }
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

/// `cadent text-target <log> <lifetime-s> <idle-s>`: a window with one text
/// box, which writes down what arrives in it. It takes the focus only when
/// nobody has touched the machine for `idle-s`, gives it back when it closes,
/// and says in its log whether it got it.
pub fn text_target(log: PathBuf, lifetime: Duration, take_focus_after_idle: f64) -> i32 {
    unsafe {
        let class = wide("CadentTextTarget");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(on_target_message),
            hInstance: GetModuleHandleW(std::ptr::null()),
            lpszClassName: class.as_ptr(),
            hbrBackground: 6 as _,
            ..std::mem::zeroed()
        };
        RegisterClassW(&definition);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("cadent test target").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            560,
            220,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window.is_null() {
            eprintln!("cadent: no window: {}", std::io::Error::last_os_error());
            return 1;
        }
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL,
            0,
            0,
            540,
            180,
            window,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        let before = GetForegroundWindow();
        let idle = idle_seconds();
        let _ = TARGET.set(Target {
            log,
            edit: edit as isize,
            restore: before as isize,
        });
        ShowWindow(window, SW_SHOWNORMAL);
        if GetForegroundWindow() != window && idle >= take_focus_after_idle {
            let theirs = GetWindowThreadProcessId(before, std::ptr::null_mut());
            let mine = GetCurrentThreadId();
            AttachThreadInput(mine, theirs, 1);
            SetForegroundWindow(window);
            AttachThreadInput(mine, theirs, 0);
        }
        let focused = GetForegroundWindow() == window;
        if focused {
            SetFocus(edit);
        }
        record(&format!(
            "\"pid\": {}, \"focused\": {focused}, \"idle_s\": {idle:.1}",
            std::process::id()
        ));
        println!("pid={} focused={focused} idle_s={idle:.1}", std::process::id());
        SetTimer(window, LIFETIME_TIMER, lifetime.as_millis() as u32, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    0
}
