//! Keys out and keys in: `SendInput`, and a low-level keyboard hook.
//!
//! The hook only watches. It never swallows a key, and its callback does no
//! more than hand the event on: a hook that holds an event past the system's
//! timeout is removed without notice.

use crate::keys::{keysym_for_vk, vk_for_keysym};
use crate::platform::{HotkeyTap, KeyEvent, Keyboard};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::RwLock;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

const MENU_MASK_VK: u16 = 0xFF;
const MODIFIER_VKS: [i32; 5] = [0x10, 0x11, 0x12, 0x5B, 0x5C];

/// Stamped on every event this process sends, so the hook can tell its own
/// input from a test driver's.
const OWN_INPUT: usize = 0x4341_4445;

#[derive(Clone, Copy)]
pub(crate) struct Key {
    pub vk: u16,
    pub scan: u16,
    pub flags: KEYBD_EVENT_FLAGS,
}

impl Key {
    pub(crate) fn down(vk: u16) -> Key {
        Key {
            vk,
            scan: 0,
            flags: 0,
        }
    }

    pub(crate) fn up(vk: u16) -> Key {
        Key {
            vk,
            scan: 0,
            flags: KEYEVENTF_KEYUP,
        }
    }
}

/// How many of `keys` the system accepted.
pub(crate) fn send(keys: &[Key], extra_info: usize) -> usize {
    if keys.is_empty() {
        return 0;
    }
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|key| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key.vk,
                    wScan: key.scan,
                    dwFlags: key.flags,
                    time: 0,
                    dwExtraInfo: extra_info,
                },
            },
        })
        .collect();
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        ) as usize
    }
}

/// A down and an up per UTF-16 unit, as `KEYEVENTF_UNICODE` wants them.
fn unicode_keys(text: &str) -> Vec<Key> {
    text.encode_utf16()
        .flat_map(|unit| {
            [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| Key {
                vk: 0,
                scan: unit,
                flags,
            })
        })
        .collect()
}

/// Every key down in order, then every key up in reverse.
pub(crate) fn chord_keys(vks: &[u16]) -> Vec<Key> {
    vks.iter()
        .map(|vk| Key::down(*vk))
        .chain(vks.iter().rev().map(|vk| Key::up(*vk)))
        .collect()
}

/// The mask key is asked for from inside the keyboard hook, and `SendInput`
/// called there runs the hook again before it returns. So the hook only
/// leaves a note, and this thread does the sending.
fn mask_sender() -> Sender<()> {
    let (requests, inbox) = channel::<()>();
    let _ = std::thread::Builder::new()
        .name("cadent-menu-mask".into())
        .spawn(move || {
            for () in inbox {
                send(&[Key::down(MENU_MASK_VK), Key::up(MENU_MASK_VK)], OWN_INPUT);
            }
        });
    requests
}

pub struct Win32Keyboard {
    mask: Sender<()>,
}

impl Win32Keyboard {
    pub fn new() -> Win32Keyboard {
        Win32Keyboard { mask: mask_sender() }
    }
}

impl Default for Win32Keyboard {
    fn default() -> Self {
        Win32Keyboard::new()
    }
}

impl Keyboard for Win32Keyboard {
    fn send_text(&self, text: &str) -> Result<bool, String> {
        let keys = unicode_keys(text);
        Ok(send(&keys, OWN_INPUT) == keys.len())
    }

    fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        let vks: Vec<u16> = keys.iter().filter_map(|k| vk_for_keysym(*k, false)).collect();
        let events = chord_keys(&vks);
        let sent = send(&events, OWN_INPUT);
        if sent != events.len() {
            return Err(format!(
                "SendInput took {sent} of {} events: {}",
                events.len(),
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    fn modifiers_down(&self) -> bool {
        MODIFIER_VKS
            .iter()
            .any(|vk| unsafe { GetAsyncKeyState(*vk) } as u16 & 0x8000 != 0)
    }

    /// A key with no meaning, pressed while the chord is held, so that letting
    /// go of the Windows key does not open the Start menu.
    fn send_mask_key(&self) {
        let _ = self.mask.send(());
    }
}

/// Where the hook hands its keys, and the thread that pumps it. The hook
/// itself only reads; `start` and `stop` are the writers.
static SINK: RwLock<Option<KeyEvent>> = RwLock::new(None);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static ACCEPT_DRIVER_KEYS: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let synthetic = event.flags & LLKHF_INJECTED != 0;
        let injected =
            synthetic && (event.dwExtraInfo == OWN_INPUT || !ACCEPT_DRIVER_KEYS.load(Ordering::Relaxed));
        let sink = SINK.read().ok().and_then(|sink| sink.clone());
        if let Some(sink) = sink {
            sink(keysym_for_vk(event.vkCode), down, injected);
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// `WH_KEYBOARD_LL` on a thread of its own, which does nothing but pump the
/// hook. With `CADENT_TEST_INJECTED_KEYS` set, keys a test driver sends count
/// as pressed by hand.
pub struct Win32HotkeyTap;

impl HotkeyTap for Win32HotkeyTap {
    fn start(&self, _combo: &str, on_event: KeyEvent) -> Result<(), String> {
        if HOOK_THREAD.load(Ordering::SeqCst) != 0 {
            return Err("the keyboard hook is already installed".into());
        }
        *SINK.write().unwrap() = Some(on_event);
        ACCEPT_DRIVER_KEYS.store(
            std::env::var_os("CADENT_TEST_INJECTED_KEYS").is_some(),
            Ordering::Relaxed,
        );
        let (installed, outcome) = channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("cadent-hotkey".into())
            .spawn(move || unsafe {
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(on_key),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                if hook.is_null() {
                    let _ = installed.send(Err(format!(
                        "SetWindowsHookExW failed: {}",
                        std::io::Error::last_os_error()
                    )));
                    return;
                }
                HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
                let _ = installed.send(Ok(()));
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(hook);
                HOOK_THREAD.store(0, Ordering::SeqCst);
            })
            .map_err(|e| e.to_string())?;
        let started = outcome
            .recv()
            .unwrap_or_else(|_| Err("the hotkey thread ended".into()));
        if started.is_err() {
            *SINK.write().unwrap() = None;
        }
        started
    }
    /// Take the hook out. The thread that pumps it ends by itself once it
    /// has, and until then no key reaches anyone.
    fn stop(&self) {
        *SINK.write().unwrap() = None;
        let thread = HOOK_THREAD.load(Ordering::SeqCst);
        if thread != 0 {
            unsafe { PostThreadMessageW(thread, WM_QUIT, 0, 0) };
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while HOOK_THREAD.load(Ordering::SeqCst) != 0 && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    fn binding(&self) -> Option<String> {
        None
    }

    fn request_permission(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_a_down_and_an_up_per_utf16_unit() {
        let keys = unicode_keys("a😀");
        assert_eq!(keys.len(), 6);
        assert!(keys.iter().all(|k| k.vk == 0));
        assert_eq!(
            keys.iter().map(|k| k.scan).collect::<Vec<_>>(),
            vec![0x61, 0x61, 0xD83D, 0xD83D, 0xDE00, 0xDE00]
        );
        assert_eq!(keys[0].flags, KEYEVENTF_UNICODE);
        assert_eq!(keys[1].flags, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }

    #[test]
    fn a_chord_releases_in_reverse() {
        let keys = chord_keys(&[0x11, 0x10, 0x56]);
        assert_eq!(
            keys.iter().map(|k| (k.vk, k.flags)).collect::<Vec<_>>(),
            vec![
                (0x11, 0),
                (0x10, 0),
                (0x56, 0),
                (0x56, KEYEVENTF_KEYUP),
                (0x10, KEYEVENTF_KEYUP),
                (0x11, KEYEVENTF_KEYUP)
            ]
        );
    }

    #[test]
    fn an_empty_send_asks_nothing_of_the_system() {
        assert_eq!(send(&[], OWN_INPUT), 0);
        assert!(Win32Keyboard::new().send_text("").unwrap());
    }

    #[test]
    fn stopping_the_tap_before_it_started_is_harmless() {
        Win32HotkeyTap.stop();
        assert_eq!(Win32HotkeyTap.rebind("<ctrl>+<alt>+f9"), Ok(()));
    }
}
