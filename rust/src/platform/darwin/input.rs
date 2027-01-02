//! Keys in and out: a listen-only event tap for the hotkey, and posted
//! keyboard events for typing and for the paste chord.

use super::ffi::*;
use super::focus::accessibility_granted;
use crate::keys::{keysym_for_mac_keycode, mac_keycode_for_keysym};
use crate::platform::{HotkeyTap, KeyEvent, Keyboard};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// `CGEventKeyboardSetUnicodeString` drops whatever is past this many
/// UTF-16 units of one event (ADR 0001).
pub(crate) const TYPE_CHUNK_UNITS: usize = 20;

/// What Cadent's own events carry, so the tap knows them from a person's and
/// from another program's.
const OWN_EVENT_TAG: i64 = 0x4361_6465;

const DEVICE_SIDE_BITS: u64 = 0x207F;

pub const ACCESSIBILITY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

const GRANT_POLL: Duration = Duration::from_secs(2);

/// The flag a modifier key sets on every event while it is down, and the bit
/// that says which side it is on.
fn modifier_flags(code: u16) -> Option<(u64, u64)> {
    Some(match code {
        59 => (FLAG_CONTROL, 0x1),
        62 => (FLAG_CONTROL, 0x2000),
        56 => (FLAG_SHIFT, 0x2),
        60 => (FLAG_SHIFT, 0x4),
        55 => (FLAG_COMMAND, 0x8),
        54 => (FLAG_COMMAND, 0x10),
        58 => (FLAG_ALTERNATE, 0x20),
        61 => (FLAG_ALTERNATE, 0x40),
        _ => return None,
    })
}

/// Whether a flags-changed event for `code` is that modifier going down. A
/// keyboard's events say which side is held; a posted event may carry only
/// the either-side flag, and then the key's last known state decides.
pub(crate) fn modifier_is_down(code: u16, flags: u64, was_down: bool) -> Option<bool> {
    let (family, side) = modifier_flags(code)?;
    Some(if flags & family == 0 {
        false
    } else if flags & DEVICE_SIDE_BITS != 0 {
        flags & side != 0
    } else {
        !was_down
    })
}

/// The `(key code, down, flags)` events of a chord: every press carries the
/// whole mask; the releases run in reverse, each dropping its own flag.
pub(crate) fn chord_events(keys: &[u16]) -> Vec<(u16, bool, u64)> {
    let flag = |key: &u16| modifier_flags(*key).map(|(family, _)| family).unwrap_or(0);
    let mut mask = keys.iter().map(flag).fold(0, |all, one| all | one);
    let mut events: Vec<_> = keys.iter().map(|key| (*key, true, mask)).collect();
    for key in keys.iter().rev() {
        mask &= !flag(key);
        events.push((*key, false, mask));
    }
    events
}

/// `units` in runs of at most `size`, never splitting a surrogate pair.
pub(crate) fn utf16_chunks(units: &[u16], size: usize) -> Vec<&[u16]> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < units.len() {
        let mut end = (start + size).min(units.len());
        let splits_a_pair = end < units.len() && (0xD800..0xDC00).contains(&units[end - 1]);
        if splits_a_pair && end - start > 1 {
            end -= 1;
        }
        chunks.push(&units[start..end]);
        start = end;
    }
    chunks
}

struct Event(CGEventRef);

impl Event {
    /// A keyboard event, carrying Cadent's tag unless it stands in for a
    /// person's key press.
    fn key(code: u16, down: bool, tagged_as_own: bool) -> Result<Event, String> {
        let event = unsafe { CGEventCreateKeyboardEvent(std::ptr::null(), code, down) };
        if event.is_null() {
            return Err("macOS would not make a keyboard event".into());
        }
        if tagged_as_own {
            unsafe { CGEventSetIntegerValueField(event, FIELD_SOURCE_USER_DATA, OWN_EVENT_TAG) };
        }
        Ok(Event(event))
    }

    fn post(&self) {
        unsafe { CGEventPost(HID_EVENT_TAP, self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

/// Post a chord of key codes as a keyboard would send it.
pub(crate) fn post_chord(keys: &[u16], tagged_as_own: bool, hold: impl FnOnce()) -> Result<(), String> {
    let mut hold = Some(hold);
    let events = chord_events(keys);
    for (index, (key, down, mask)) in events.iter().enumerate() {
        let event = Event::key(*key, *down, tagged_as_own)?;
        let held = if *down {
            keys
        } else {
            &keys[..2 * keys.len() - 1 - index]
        };
        let sides = held
            .iter()
            .filter_map(|key| modifier_flags(*key))
            .fold(0, |all, (_, side)| all | side);
        unsafe { CGEventSetFlags(event.0, mask | if tagged_as_own { 0 } else { sides }) };
        event.post();
        if index + 1 == keys.len() {
            if let Some(hold) = hold.take() {
                hold();
            }
        }
    }
    Ok(())
}

pub struct DarwinKeyboard;

impl Keyboard for DarwinKeyboard {
    fn send_text(&self, text: &str) -> Result<bool, String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        for chunk in utf16_chunks(&units, TYPE_CHUNK_UNITS) {
            for down in [true, false] {
                let event = Event::key(0, down, true)?;
                unsafe { CGEventKeyboardSetUnicodeString(event.0, chunk.len() as _, chunk.as_ptr()) };
                event.post();
            }
        }
        Ok(true)
    }

    fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        let codes: Vec<u16> = keys
            .iter()
            .filter_map(|keysym| mac_keycode_for_keysym(*keysym))
            .collect();
        if codes.len() != keys.len() {
            return Err("the chord names a key macOS has no code for".into());
        }
        post_chord(&codes, true, || {})
    }

    fn modifiers_down(&self) -> bool {
        let held = unsafe { CGEventSourceFlagsState(HID_SYSTEM_STATE) };
        held & (FLAG_COMMAND | FLAG_SHIFT | FLAG_ALTERNATE | FLAG_CONTROL) != 0
    }
}

struct Tap {
    on_event: KeyEvent,
    count_posted_keys: bool,
    log_posted_keys: bool,
    port: Cell<CFMachPortRef>,
    modifiers_down: RefCell<HashSet<u16>>,
}

unsafe extern "C" fn on_tap(
    _proxy: *mut c_void,
    kind: u32,
    event: CGEventRef,
    info: *mut c_void,
) -> CGEventRef {
    let tap = &*(info as *const Tap);
    match kind {
        EVENT_TAP_DISABLED_BY_TIMEOUT | EVENT_TAP_DISABLED_BY_USER_INPUT => {
            CGEventTapEnable(tap.port.get(), true);
        }
        EVENT_KEY_DOWN | EVENT_KEY_UP | EVENT_FLAGS_CHANGED => {
            let code = CGEventGetIntegerValueField(event, FIELD_KEYCODE) as u16;
            let down = match kind {
                EVENT_KEY_DOWN => Some(true),
                EVENT_KEY_UP => Some(false),
                _ => {
                    let mut held = tap.modifiers_down.borrow_mut();
                    let down = modifier_is_down(code, CGEventGetFlags(event), held.contains(&code));
                    match down {
                        Some(true) => held.insert(code),
                        _ => held.remove(&code),
                    };
                    down
                }
            };
            if let Some(down) = down {
                let ours = CGEventGetIntegerValueField(event, FIELD_SOURCE_USER_DATA) == OWN_EVENT_TAG;
                let posted = CGEventGetIntegerValueField(event, FIELD_SOURCE_PID) != 0;
                let injected = ours || (posted && !tap.count_posted_keys);
                if tap.log_posted_keys && posted {
                    crate::info!(
                        "hotkey: posted event kind={kind} code={code} flags={:#x} down={down} own={ours} ignored={injected}",
                        CGEventGetFlags(event)
                    );
                }
                (tap.on_event)(keysym_for_mac_keycode(code), down, injected);
            }
        }
        _ => {}
    }
    event
}

/// Listen until the Accessibility grant goes away. `false` when macOS would
/// not make the tap at all.
unsafe fn listen(tap: &Tap) -> bool {
    let wanted = 1u64 << EVENT_KEY_DOWN | 1 << EVENT_KEY_UP | 1 << EVENT_FLAGS_CHANGED;
    let port = CGEventTapCreate(
        SESSION_EVENT_TAP,
        HEAD_INSERT_EVENT_TAP,
        TAP_LISTEN_ONLY,
        wanted,
        on_tap,
        tap as *const Tap as *mut c_void,
    );
    if port.is_null() {
        return false;
    }
    tap.port.set(port);
    let source = CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0);
    let run_loop = CFRunLoopGetCurrent();
    CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
    CGEventTapEnable(port, true);
    crate::info!("hotkey: the event tap is listening");
    while accessibility_granted() {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, GRANT_POLL.as_secs_f64(), 0);
        if !CGEventTapIsEnabled(port) {
            CGEventTapEnable(port, true);
        }
    }
    CFRunLoopRemoveSource(run_loop, source, kCFRunLoopCommonModes);
    CFMachPortInvalidate(port);
    CFRelease(source);
    CFRelease(port);
    tap.modifiers_down.borrow_mut().clear();
    true
}

/// A listen-only event tap on a thread of its own (ADR 0002). It is made
/// only once Accessibility is granted: asking earlier would raise macOS's
/// Input Monitoring prompt, the second permission Cadent does not ask for.
/// A tap the system switches off for being slow is switched back on.
#[derive(Default)]
pub struct DarwinHotkeyTap {
    started: AtomicBool,
}

impl HotkeyTap for DarwinHotkeyTap {
    fn start(&self, _combo: &str, on_event: KeyEvent) -> Result<(), String> {
        if self.started.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        std::thread::Builder::new()
            .name("cadent-hotkey".into())
            .spawn(move || {
                let tap = Tap {
                    on_event,
                    count_posted_keys: std::env::var_os("CADENT_TEST_INJECTED_KEYS").is_some(),
                    log_posted_keys: std::env::var_os("CADENT_LOG_POSTED_KEYS").is_some(),
                    port: Cell::new(std::ptr::null_mut()),
                    modifiers_down: RefCell::default(),
                };
                let mut said_waiting = false;
                loop {
                    if !accessibility_granted() {
                        if !said_waiting {
                            crate::warn!("hotkey: waiting for the Accessibility permission");
                            said_waiting = true;
                        }
                    } else if unsafe { listen(&tap) } {
                        crate::warn!("hotkey: the Accessibility permission went away; the tap is closed");
                        said_waiting = true;
                    } else {
                        crate::warn!("hotkey: macOS would not make the event tap");
                    }
                    std::thread::sleep(GRANT_POLL);
                }
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn binding(&self) -> Option<String> {
        None
    }

    fn request_permission(&self) {
        if let Err(e) = std::process::Command::new("open")
            .arg(ACCESSIBILITY_SETTINGS_URL)
            .spawn()
        {
            crate::warn!("could not open System Settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_events_drain_modifier_flags_on_release() {
        let (command, shift, v) = (FLAG_COMMAND, FLAG_SHIFT, 9);
        assert_eq!(
            chord_events(&[55, 56, v]),
            vec![
                (55, true, command | shift),
                (56, true, command | shift),
                (v, true, command | shift),
                (v, false, command | shift),
                (56, false, command),
                (55, false, 0),
            ]
        );
    }

    #[test]
    fn typing_is_cut_at_twenty_units_and_never_inside_a_pair() {
        let units: Vec<u16> = "a"
            .repeat(19)
            .encode_utf16()
            .chain("😀b".encode_utf16())
            .collect();
        let chunks = utf16_chunks(&units, TYPE_CHUNK_UNITS);
        assert_eq!(chunks.iter().map(|c| c.len()).collect::<Vec<_>>(), vec![19, 3]);
        assert_eq!(String::from_utf16(chunks[1]).unwrap(), "😀b");
        assert_eq!(utf16_chunks(&units[..19], TYPE_CHUNK_UNITS).len(), 1);
        assert!(utf16_chunks(&[], TYPE_CHUNK_UNITS).is_empty());
        let lone = [0xD83D, 0xDE00];
        assert_eq!(utf16_chunks(&lone, 1), vec![&lone[..1], &lone[1..]]);
    }

    #[test]
    fn a_keyboards_flags_say_which_side_is_held() {
        let left_ctrl = FLAG_CONTROL | 0x1;
        assert_eq!(modifier_is_down(59, left_ctrl, false), Some(true));
        assert_eq!(modifier_is_down(62, left_ctrl | 0x2000, false), Some(true));
        assert_eq!(modifier_is_down(62, left_ctrl, true), Some(false));
        assert_eq!(modifier_is_down(59, 0, true), Some(false));
        assert_eq!(
            modifier_is_down(54, FLAG_COMMAND | 0x10 | left_ctrl, false),
            Some(true)
        );
        assert_eq!(modifier_is_down(57, 0x1_0000, false), None);
    }

    #[test]
    fn a_posted_modifier_without_a_side_toggles() {
        assert_eq!(modifier_is_down(59, FLAG_CONTROL, false), Some(true));
        assert_eq!(modifier_is_down(59, FLAG_CONTROL, true), Some(false));
    }

    #[test]
    fn modifiers_down_reads_the_keyboard_state() {
        let _ = DarwinKeyboard.modifiers_down();
    }
}
