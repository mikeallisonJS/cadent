//! Typing through `zwp_virtual_keyboard_v1`, which the wlroots family of
//! compositors offers (ADR 0007): `vkeyboard.py`, ported.
//!
//! The client brings its own keymap, so any character types with no dialog
//! and whatever layout the user has. Each run of text uploads a keymap that
//! holds just the keysyms it needs, one key apiece, then presses those keys.
//! The paste chord goes the same way, with the modifier state sent
//! explicitly: a virtual keyboard's modifier keys do not move it by
//! themselves.

use std::io::Write;
use std::os::fd::{AsFd, FromRawFd};
use std::sync::Mutex;
use std::time::Instant;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

const KEYMAP_FORMAT_XKB_V1: u32 = 1;
const RELEASED: u32 = 0;
const PRESSED: u32 = 1;
/// The first keycode a keymap of ours gives out. The `key` request takes
/// the evdev code, which is the xkb one less eight.
const KEYCODE_BASE: u32 = 9;
const EVDEV_OFFSET: u32 = 8;
pub const MOST_KEYSYMS_IN_A_KEYMAP: usize = 200;

/// A modifier key: how a keymap spells it, the real modifier it sets, and
/// that modifier's bit in the state a keyboard reports.
struct Modifier {
    keysym: u32,
    name: &'static str,
    real: &'static str,
    mask: u32,
}

const MODIFIERS: [Modifier; 8] = [
    Modifier {
        keysym: 0xFFE1,
        name: "Shift_L",
        real: "Shift",
        mask: 0x01,
    },
    Modifier {
        keysym: 0xFFE2,
        name: "Shift_R",
        real: "Shift",
        mask: 0x01,
    },
    Modifier {
        keysym: 0xFFE3,
        name: "Control_L",
        real: "Control",
        mask: 0x04,
    },
    Modifier {
        keysym: 0xFFE4,
        name: "Control_R",
        real: "Control",
        mask: 0x04,
    },
    Modifier {
        keysym: 0xFFE9,
        name: "Alt_L",
        real: "Mod1",
        mask: 0x08,
    },
    Modifier {
        keysym: 0xFFEA,
        name: "Alt_R",
        real: "Mod1",
        mask: 0x08,
    },
    Modifier {
        keysym: 0xFFEB,
        name: "Super_L",
        real: "Mod4",
        mask: 0x40,
    },
    Modifier {
        keysym: 0xFFEC,
        name: "Super_R",
        real: "Mod4",
        mask: 0x40,
    },
];

const NAMED: [(u32, &str); 14] = [
    (0xFF0D, "Return"),
    (0xFF09, "Tab"),
    (0xFF08, "BackSpace"),
    (0xFF1B, "Escape"),
    (0xFFFF, "Delete"),
    (0xFF50, "Home"),
    (0xFF51, "Left"),
    (0xFF52, "Up"),
    (0xFF53, "Right"),
    (0xFF54, "Down"),
    (0xFF55, "Prior"),
    (0xFF56, "Next"),
    (0xFF57, "End"),
    (0xFF63, "Insert"),
];

fn modifier(keysym: u32) -> Option<&'static Modifier> {
    MODIFIERS.iter().find(|modifier| modifier.keysym == keysym)
}

/// How a keymap file spells `keysym`, or `None` for one it has no spelling
/// for.
pub fn keysym_name(keysym: u32) -> Option<String> {
    if let Some(modifier) = modifier(keysym) {
        return Some(modifier.name.to_string());
    }
    if let Some((_, name)) = NAMED.iter().find(|(named, _)| *named == keysym) {
        return Some(name.to_string());
    }
    if (crate::keys::XK_F1..crate::keys::XK_F1 + 12).contains(&keysym) {
        return Some(format!("F{}", keysym - crate::keys::XK_F1 + 1));
    }
    if keysym >= crate::keys::UNICODE_KEYSYM_BASE {
        return Some(format!("U{:04X}", keysym - crate::keys::UNICODE_KEYSYM_BASE));
    }
    ((0x20..0x7F).contains(&keysym) || (0xA0..0x100).contains(&keysym)).then(|| format!("U{keysym:04X}"))
}

/// An XKB keymap that gives each keysym a key of its own, from
/// `KEYCODE_BASE` upward.
pub fn build_keymap(keysyms: &[u32]) -> String {
    let mut text = format!(
        "xkb_keymap {{\nxkb_keycodes \"cadent\" {{ minimum = 8; maximum = {};\n",
        KEYCODE_BASE as usize + keysyms.len()
    );
    for index in 0..keysyms.len() {
        text.push_str(&format!("<K{index}> = {};\n", KEYCODE_BASE as usize + index));
    }
    text.push_str("};\nxkb_types \"cadent\" { include \"complete\" };\nxkb_compat \"cadent\" { include \"complete\" };\nxkb_symbols \"cadent\" {\n");
    for (index, keysym) in keysyms.iter().enumerate() {
        if let Some(name) = keysym_name(*keysym) {
            text.push_str(&format!("key <K{index}> {{ [ {name} ] }};\n"));
        }
    }
    for (index, keysym) in keysyms.iter().enumerate() {
        if let Some(modifier) = modifier(*keysym) {
            text.push_str(&format!("modifier_map {} {{ <K{index}> }};\n", modifier.real));
        }
    }
    text.push_str("};\n};\n");
    text
}

/// The evdev code of the key a keymap of ours gives the keysym at `index`.
pub fn evdev_code(index: usize) -> u32 {
    KEYCODE_BASE + index as u32 - EVDEV_OFFSET
}

/// The keysyms of `wanted`, each once, in the order they first appear.
pub fn distinct(wanted: &[u32]) -> Vec<u32> {
    let mut seen = Vec::new();
    for keysym in wanted {
        if !seen.contains(keysym) {
            seen.push(*keysym);
        }
    }
    seen
}

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardV1);

struct Wire {
    queue: EventQueue<State>,
    keyboard: ZwpVirtualKeyboardV1,
    loaded: Vec<u32>,
    started: Instant,
}

impl Wire {
    fn sync(&mut self) -> Result<(), String> {
        self.queue
            .roundtrip(&mut State)
            .map(|_| ())
            .map_err(|e| format!("the virtual keyboard's connection: {e}"))
    }

    fn load(&mut self, keysyms: &[u32]) -> Result<(), String> {
        if self.loaded == keysyms {
            return Ok(());
        }
        let mut text = build_keymap(keysyms).into_bytes();
        text.push(0);
        let fd = unsafe { libc::memfd_create(c"cadent-keymap".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(format!("no keymap file: {}", std::io::Error::last_os_error()));
        }
        let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
        file.write_all(&text)
            .map_err(|e| format!("no keymap file: {e}"))?;
        self.keyboard
            .keymap(KEYMAP_FORMAT_XKB_V1, file.as_fd(), text.len() as u32);
        self.sync()?;
        self.loaded = keysyms.to_vec();
        Ok(())
    }

    fn key(&self, index: usize, state: u32) {
        let millis = self.started.elapsed().as_millis() as u32;
        self.keyboard.key(millis, evdev_code(index), state);
    }

    fn type_keysyms(&mut self, keysyms: &[u32]) -> Result<(), String> {
        for run in keysyms.chunks(MOST_KEYSYMS_IN_A_KEYMAP) {
            let keys = distinct(run);
            self.load(&keys)?;
            for keysym in run {
                let index = keys.iter().position(|key| key == keysym).unwrap_or(0);
                self.key(index, PRESSED);
                self.key(index, RELEASED);
            }
            self.sync()?;
        }
        Ok(())
    }

    fn chord(&mut self, keysyms: &[u32]) -> Result<(), String> {
        let keys = distinct(keysyms);
        self.load(&keys)?;
        let index = |keysym: &u32| keys.iter().position(|key| key == keysym).unwrap_or(0);
        let mut mask = 0;
        for keysym in keysyms {
            if let Some(modifier) = modifier(*keysym) {
                mask |= modifier.mask;
                self.keyboard.modifiers(mask, 0, 0, 0);
            }
            self.key(index(keysym), PRESSED);
        }
        for keysym in keysyms.iter().rev() {
            self.key(index(keysym), RELEASED);
            if let Some(modifier) = modifier(*keysym) {
                mask &= !modifier.mask;
                self.keyboard.modifiers(mask, 0, 0, 0);
            }
        }
        self.sync()
    }
}

pub struct VirtualKeyboard {
    wire: Mutex<Wire>,
}

impl VirtualKeyboard {
    /// A virtual keyboard on the session's compositor, or `None` where it
    /// offers none: KWin and Mutter do not.
    pub fn connect() -> Option<VirtualKeyboard> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, queue) = registry_queue_init::<State>(&conn).ok()?;
        let handle = queue.handle();
        let manager: ZwpVirtualKeyboardManagerV1 = globals.bind(&handle, 1..=1, ()).ok()?;
        let seat: WlSeat = globals.bind(&handle, 1..=1, ()).ok()?;
        let keyboard = manager.create_virtual_keyboard(&seat, &handle, ());
        let mut wire = Wire {
            queue,
            keyboard,
            loaded: Vec::new(),
            started: Instant::now(),
        };
        wire.sync().ok()?;
        Some(VirtualKeyboard {
            wire: Mutex::new(wire),
        })
    }

    /// Type `text`. `Err` is a failure the compositor's connection reports.
    pub fn send_text(&self, text: &str) -> Result<(), String> {
        let keysyms: Vec<u32> = text.chars().map(crate::keys::keysym_for_char).collect();
        self.wire.lock().unwrap().type_keysyms(&keysyms)
    }

    /// Press `keys` in order and let them go in reverse, as a chord.
    pub fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        self.wire.lock().unwrap().chord(keys)
    }
}

/// `cadent virtual-keyboard type <text>` and `cadent virtual-keyboard chord
/// <chord>`: a test driver that types or presses on the session's
/// compositor, as `press-keys` does through the portal.
pub fn drive(args: &[String]) -> i32 {
    let Some(keyboard) = VirtualKeyboard::connect() else {
        eprintln!("cadent virtual-keyboard: this compositor offers no virtual keyboard");
        return 1;
    };
    let outcome = match (args.first().map(String::as_str), args.get(1)) {
        (Some("type"), Some(text)) => keyboard.send_text(text),
        (Some("chord"), Some(chord)) => keyboard.send_chord(&crate::keys::parse_paste_chord(chord)),
        _ => Err("usage: cadent virtual-keyboard type <text> | chord <chord>".into()),
    };
    match outcome {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cadent virtual-keyboard: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_keysym_gets_a_key_of_its_own_and_modifiers_are_mapped() {
        let keymap = build_keymap(&[0xFFE3, 'v' as u32, 0x0100_20AC, 0xFF0D]);
        for line in [
            "xkb_keycodes \"cadent\" { minimum = 8; maximum = 13;",
            "<K0> = 9;",
            "<K3> = 12;",
            "key <K0> { [ Control_L ] };",
            "key <K1> { [ U0076 ] };",
            "key <K2> { [ U20AC ] };",
            "key <K3> { [ Return ] };",
            "modifier_map Control { <K0> };",
        ] {
            assert!(keymap.lines().any(|found| found == line), "{line}\n{keymap}");
        }
        assert_eq!(keymap.matches("modifier_map").count(), 1);
    }

    #[test]
    fn keys_are_named_as_a_keymap_spells_them() {
        assert_eq!(keysym_name('a' as u32).as_deref(), Some("U0061"));
        assert_eq!(keysym_name(0xE9).as_deref(), Some("U00E9"));
        assert_eq!(keysym_name(0x0101_F600).as_deref(), Some("U1F600"));
        assert_eq!(keysym_name(0xFFEB).as_deref(), Some("Super_L"));
        assert_eq!(keysym_name(crate::keys::XK_F1 + 8).as_deref(), Some("F9"));
        assert_eq!(keysym_name(0xFF09).as_deref(), Some("Tab"));
        assert_eq!(keysym_name(0x7F), None);
    }

    #[test]
    fn the_key_request_takes_the_evdev_code() {
        assert_eq!(evdev_code(0), 1);
        assert_eq!(evdev_code(5), 6);
    }

    #[test]
    fn a_repeated_character_shares_its_key() {
        assert_eq!(distinct(&[104, 101, 108, 108, 111]), vec![104, 101, 108, 111]);
    }
}
