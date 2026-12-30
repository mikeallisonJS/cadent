//! The Whole tier: everything that talks to an X server (ADR 0007, ADR 0008).
//!
//! The hotkey is an XRecord tap, typing is XTEST, the paste rung owns the
//! CLIPBOARD selection, and the focused app is read from EWMH properties. X11
//! has no grant to ask for, and no failure is swallowed: an XTEST error or an
//! exhausted scratch keycode is an `Err`.

use super::{
    capabilities_for, Clipboard, FocusedApp, HotkeyTap, KeyEvent, Keyboard, Pill, PillState, Platform, Tier,
};
use crate::keys::{keysym_for_char, XK_SHIFT_L};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::record::ConnectionExt as _;
use x11rb::protocol::shape::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    self, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::{record, shape, xfixes, xtest, Event};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const REMAP_SETTLE: Duration = Duration::from_millis(30);
const GATE_TAIL: Duration = Duration::from_millis(80);
const SELECTION_WAIT: Duration = Duration::from_millis(500);
const HELD_MODIFIER_MASK: u16 = 1 | 4 | 8 | 64;
const TEXT_TARGETS: [&str; 5] = [
    "UTF8_STRING",
    "STRING",
    "TEXT",
    "text/plain;charset=utf-8",
    "text/plain",
];

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn connect() -> Result<(RustConnection, usize), String> {
    x11rb::connect(None).map_err(|e| format!("no X server: {e}"))
}

fn require(conn: &RustConnection, name: &'static str) -> Result<(), String> {
    match conn.extension_information(name).map_err(err)? {
        Some(_) => Ok(()),
        None => Err(format!("the X server has no {name} extension")),
    }
}

/// Injected-event suppression as a state gate. XTEST fakes reach XRecord
/// indistinguishable from real keys, so the keyboard raises this around every
/// send and the tap reports what it sees meanwhile as injected.
#[derive(Default)]
pub struct InjectionGate {
    state: Mutex<(u32, Option<Instant>)>,
}

impl InjectionGate {
    fn enter(&self) {
        self.state.lock().unwrap().0 += 1;
    }

    fn leave(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 -= 1;
        state.1 = Some(Instant::now() + GATE_TAIL);
    }

    pub fn active(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.0 > 0 || state.1.map(|until| Instant::now() < until).unwrap_or(false)
    }
}

struct Keymap {
    min: u8,
    per: usize,
    keysyms: Vec<u32>,
}

impl Keymap {
    fn fetch(conn: &RustConnection) -> Result<Keymap, String> {
        let setup = conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let reply = conn
            .get_keyboard_mapping(min, max - min + 1)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        Ok(Keymap {
            min,
            per: reply.keysyms_per_keycode as usize,
            keysyms: reply.keysyms,
        })
    }

    fn row(&self, keycode: u8) -> &[u32] {
        let start = (keycode - self.min) as usize * self.per;
        self.keysyms.get(start..start + self.per).unwrap_or(&[])
    }

    fn codes(&self) -> impl Iterator<Item = u8> + '_ {
        (0..self.keysyms.len() / self.per.max(1)).map(move |i| self.min + i as u8)
    }

    /// The key that produces `keysym` unshifted or with Shift, unshifted first.
    fn find(&self, keysym: u32) -> Option<(u8, bool)> {
        for level in 0..2usize.min(self.per) {
            if let Some(code) = self.codes().find(|c| self.row(*c).get(level) == Some(&keysym)) {
                return Some((code, level == 1));
            }
        }
        None
    }

    fn scratch(&self) -> Option<u8> {
        self.codes().find(|c| self.row(*c).iter().all(|k| *k == 0))
    }

    fn base_keysym(&self, keycode: u8) -> Option<u32> {
        if keycode < self.min {
            return None;
        }
        let keysym = *self.row(keycode).first()?;
        match keysym {
            0 => None,
            0x41..=0x5A => Some(keysym + 0x20),
            _ => Some(keysym),
        }
    }
}

pub struct X11Keyboard {
    conn: Mutex<RustConnection>,
    root: u32,
    gate: Arc<InjectionGate>,
}

impl X11Keyboard {
    fn new(gate: Arc<InjectionGate>) -> Result<Self, String> {
        let (conn, screen) = connect()?;
        let root = conn.setup().roots[screen].root;
        Ok(X11Keyboard {
            conn: Mutex::new(conn),
            root,
            gate,
        })
    }

    fn fake(&self, conn: &RustConnection, press: bool, code: u8) -> Result<(), String> {
        let kind = if press {
            xproto::KEY_PRESS_EVENT
        } else {
            xproto::KEY_RELEASE_EVENT
        };
        conn.xtest_fake_input(kind, code, 0, self.root, 0, 0, 0)
            .map_err(err)?
            .check()
            .map_err(err)
    }

    fn press(&self, conn: &RustConnection, code: u8, shift: Option<u8>) -> Result<(), String> {
        if let Some(shift) = shift {
            self.fake(conn, true, shift)?;
        }
        self.fake(conn, true, code)?;
        self.fake(conn, false, code)?;
        if let Some(shift) = shift {
            self.fake(conn, false, shift)?;
        }
        Ok(())
    }

    fn press_scratch(
        &self,
        conn: &RustConnection,
        map: &Keymap,
        scratch: u8,
        keysym: u32,
    ) -> Result<(), String> {
        let remap = |to: u32| -> Result<(), String> {
            conn.change_keyboard_mapping(1, scratch, map.per as u8, &vec![to; map.per])
                .map_err(err)?
                .check()
                .map_err(err)
        };
        remap(keysym)?;
        std::thread::sleep(REMAP_SETTLE);
        let pressed = self.press(conn, scratch, None);
        std::thread::sleep(REMAP_SETTLE);
        let restored = remap(0);
        pressed.and(restored)
    }

    fn type_text(&self, conn: &RustConnection, text: &str) -> Result<(), String> {
        require(conn, xtest::X11_EXTENSION_NAME)?;
        let map = Keymap::fetch(conn)?;
        let shift = map.find(XK_SHIFT_L).map(|(code, _)| code);
        let mut scratch = None;
        for c in text.chars() {
            let keysym = keysym_for_char(c);
            if let Some((code, shifted)) = map.find(keysym) {
                self.press(conn, code, if shifted { shift } else { None })?;
                continue;
            }
            if scratch.is_none() {
                scratch = Some(
                    map.scratch()
                        .ok_or("no free keycode to type a character the layout lacks")?,
                );
            }
            self.press_scratch(conn, &map, scratch.expect("set above"), keysym)?;
        }
        Ok(())
    }
}

impl Keyboard for X11Keyboard {
    fn send_text(&self, text: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap();
        self.gate.enter();
        let outcome = self.type_text(&conn, text);
        self.gate.leave();
        outcome.map(|()| true)
    }

    fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        self.gate.enter();
        let outcome = (|| {
            require(&conn, xtest::X11_EXTENSION_NAME)?;
            let map = Keymap::fetch(&conn)?;
            let codes = keys
                .iter()
                .map(|k| {
                    map.find(*k)
                        .map(|(code, _)| code)
                        .ok_or(format!("no key produces keysym {k:#x}"))
                })
                .collect::<Result<Vec<u8>, String>>()?;
            for code in &codes {
                self.fake(&conn, true, *code)?;
            }
            for code in codes.iter().rev() {
                self.fake(&conn, false, *code)?;
            }
            Ok(())
        })();
        self.gate.leave();
        outcome
    }

    fn modifiers_down(&self) -> bool {
        let conn = self.conn.lock().unwrap();
        conn.query_pointer(self.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| u16::from(reply.mask) & HELD_MODIFIER_MASK != 0)
            .unwrap_or(false)
    }
}

#[derive(Default)]
struct SelectionState {
    served: Option<String>,
    owner_changes: u64,
    owner_changes_to_us: u64,
}

struct Atoms {
    clipboard: u32,
    targets: u32,
    utf8: u32,
    scratch: u32,
    text: Vec<u32>,
}

/// Owns the CLIPBOARD selection to paste. One thread answers requests for the
/// text held and counts XFixes owner notifications, whose total is the
/// sequence number.
pub struct X11Clipboard {
    conn: Arc<RustConnection>,
    window: u32,
    atoms: Arc<Atoms>,
    state: Arc<(Mutex<SelectionState>, Condvar)>,
    replies: Mutex<Receiver<Option<String>>>,
}

impl X11Clipboard {
    fn new() -> Result<Self, String> {
        let (conn, screen) = connect()?;
        require(&conn, xfixes::X11_EXTENSION_NAME)?;
        conn.xfixes_query_version(5, 0)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        let atom = |name: &str| -> Result<u32, String> {
            Ok(conn
                .intern_atom(false, name.as_bytes())
                .map_err(err)?
                .reply()
                .map_err(err)?
                .atom)
        };
        let atoms = Arc::new(Atoms {
            clipboard: atom("CLIPBOARD")?,
            targets: atom("TARGETS")?,
            utf8: atom("UTF8_STRING")?,
            scratch: atom("CADENT_SELECTION")?,
            text: TEXT_TARGETS.iter().map(|n| atom(n)).collect::<Result<_, _>>()?,
        });
        let root = &conn.setup().roots[screen];
        let window = conn.generate_id().map_err(err)?;
        conn.create_window(
            0,
            window,
            root.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(err)?;
        conn.xfixes_select_selection_input(
            window,
            atoms.clipboard,
            xfixes::SelectionEventMask::SET_SELECTION_OWNER,
        )
        .map_err(err)?;
        conn.flush().map_err(err)?;
        let conn = Arc::new(conn);
        let state = Arc::new((Mutex::new(SelectionState::default()), Condvar::new()));
        let (reply_tx, reply_rx) = channel();
        let service = Service {
            conn: conn.clone(),
            window,
            atoms: atoms.clone(),
            state: state.clone(),
            replies: reply_tx,
        };
        std::thread::Builder::new()
            .name("cadent-x11-selection".into())
            .spawn(move || service.run())
            .map_err(err)?;
        Ok(X11Clipboard {
            conn,
            window,
            atoms,
            state,
            replies: Mutex::new(reply_rx),
        })
    }
}

struct Service {
    conn: Arc<RustConnection>,
    window: u32,
    atoms: Arc<Atoms>,
    state: Arc<(Mutex<SelectionState>, Condvar)>,
    replies: Sender<Option<String>>,
}

impl Service {
    fn run(self) {
        loop {
            let event = match self.conn.wait_for_event() {
                Ok(event) => event,
                Err(_) => return,
            };
            match event {
                Event::XfixesSelectionNotify(e) => {
                    let (lock, changed) = &*self.state;
                    let mut state = lock.lock().unwrap();
                    state.owner_changes += 1;
                    if e.owner == self.window {
                        state.owner_changes_to_us += 1;
                    } else {
                        state.served = None;
                    }
                    changed.notify_all();
                }
                Event::SelectionRequest(e) => self.serve(e),
                Event::SelectionNotify(e) => {
                    let _ = self.replies.send(self.receive(e));
                }
                _ => {}
            }
        }
    }

    fn serve(&self, e: xproto::SelectionRequestEvent) {
        let text = self.state.0.lock().unwrap().served.clone();
        let property = if e.property == x11rb::NONE {
            e.target
        } else {
            e.property
        };
        let mut answered = x11rb::NONE;
        if let (Some(text), true) = (text, e.selection == self.atoms.clipboard) {
            if e.target == self.atoms.targets {
                let mut list = vec![self.atoms.targets];
                list.extend(&self.atoms.text);
                if self
                    .conn
                    .change_property32(PropMode::REPLACE, e.requestor, property, AtomEnum::ATOM, &list)
                    .is_ok()
                {
                    answered = property;
                }
            } else if self.atoms.text.contains(&e.target)
                && self
                    .conn
                    .change_property8(
                        PropMode::REPLACE,
                        e.requestor,
                        property,
                        e.target,
                        text.as_bytes(),
                    )
                    .is_ok()
            {
                answered = property;
            }
        }
        let notify = xproto::SelectionNotifyEvent {
            response_type: xproto::SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: answered,
        };
        let _ = self
            .conn
            .send_event(false, e.requestor, EventMask::NO_EVENT, notify);
        let _ = self.conn.flush();
    }

    fn receive(&self, e: xproto::SelectionNotifyEvent) -> Option<String> {
        if e.property == x11rb::NONE {
            return None;
        }
        let reply = self
            .conn
            .get_property(true, self.window, e.property, AtomEnum::ANY, 0, u32::MAX / 4)
            .ok()?
            .reply()
            .ok()?;
        (reply.type_ == self.atoms.utf8).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    }
}

impl Clipboard for X11Clipboard {
    fn get_text(&self) -> Option<String> {
        if let Some(text) = self.state.0.lock().unwrap().served.clone() {
            return Some(text);
        }
        let replies = self.replies.lock().unwrap();
        while replies.try_recv().is_ok() {}
        let owner = self
            .conn
            .get_selection_owner(self.atoms.clipboard)
            .ok()?
            .reply()
            .ok()?
            .owner;
        if owner == x11rb::NONE {
            return None;
        }
        self.conn
            .convert_selection(
                self.window,
                self.atoms.clipboard,
                self.atoms.utf8,
                self.atoms.scratch,
                x11rb::CURRENT_TIME,
            )
            .ok()?;
        self.conn.flush().ok()?;
        replies.recv_timeout(SELECTION_WAIT).ok().flatten()
    }

    fn set_text(&self, text: &str, _exclude_from_history: bool) -> Result<(), String> {
        let (lock, changed) = &*self.state;
        let before = {
            let mut state = lock.lock().unwrap();
            state.served = Some(text.to_string());
            state.owner_changes_to_us
        };
        self.conn
            .set_selection_owner(self.window, self.atoms.clipboard, x11rb::CURRENT_TIME)
            .map_err(err)?;
        let owner = self
            .conn
            .get_selection_owner(self.atoms.clipboard)
            .map_err(err)?
            .reply()
            .map_err(err)?
            .owner;
        if owner != self.window {
            lock.lock().unwrap().served = None;
            return Err("could not take ownership of the X selection".into());
        }
        let state = lock.lock().unwrap();
        let _ = changed.wait_timeout_while(state, SELECTION_WAIT, |s| s.owner_changes_to_us <= before);
        Ok(())
    }

    fn sequence_number(&self) -> u64 {
        self.state.0.lock().unwrap().owner_changes
    }
}

/// Identity from `WM_CLASS` of the active window, else "unknown". Today's app
/// resolves that through the desktop files to a desktop id (ADR 0009); the
/// prototype stops at the class name.
pub struct X11FocusedApp {
    conn: Mutex<RustConnection>,
    root: u32,
    active_window: u32,
}

impl X11FocusedApp {
    fn new() -> Result<Self, String> {
        let (conn, screen) = connect()?;
        let root = conn.setup().roots[screen].root;
        let active_window = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .map_err(err)?
            .reply()
            .map_err(err)?
            .atom;
        Ok(X11FocusedApp {
            conn: Mutex::new(conn),
            root,
            active_window,
        })
    }

    fn lookup(&self) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        let active = conn
            .get_property(false, self.root, self.active_window, AtomEnum::ANY, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let window = active.value32()?.next().filter(|w| *w != 0)?;
        let class = conn
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        let name = class.value.split(|b| *b == 0).rfind(|part| !part.is_empty())?;
        Some(String::from_utf8_lossy(name).to_lowercase())
    }
}

impl FocusedApp for X11FocusedApp {
    fn name(&self) -> String {
        self.lookup().unwrap_or_else(|| "unknown".into())
    }

    fn permission_granted(&self) -> bool {
        true
    }
}

/// The XRecord tap: listen-only, press and release, sided modifiers, no grant.
pub struct X11HotkeyTap {
    gate: Arc<InjectionGate>,
}

impl HotkeyTap for X11HotkeyTap {
    fn start(&self, _combo: &str, on_event: KeyEvent) -> Result<(), String> {
        let (control, _) = connect()?;
        let (data, _) = connect()?;
        require(&control, record::X11_EXTENSION_NAME)?;
        let context = control.generate_id().map_err(err)?;
        let range = record::Range {
            device_events: record::Range8 {
                first: xproto::KEY_PRESS_EVENT,
                last: xproto::KEY_RELEASE_EVENT,
            },
            ..Default::default()
        };
        control
            .record_create_context(context, 0, &[record::CS::ALL_CLIENTS.into()], &[range])
            .map_err(err)?
            .check()
            .map_err(err)?;
        let gate = self.gate.clone();
        std::thread::Builder::new()
            .name("cadent-x11-record".into())
            .spawn(move || {
                let mut keymap = Keymap::fetch(&control).ok();
                let cookie = match data.record_enable_context(context) {
                    Ok(cookie) => cookie,
                    Err(e) => {
                        crate::warn!("hotkey: XRecord could not start: {e}");
                        return;
                    }
                };
                for reply in cookie {
                    let reply = match reply {
                        Ok(reply) => reply,
                        Err(e) => {
                            crate::warn!("hotkey: the X connection failed: {e}");
                            return;
                        }
                    };
                    if reply.category != 0 {
                        continue;
                    }
                    for event in reply.data.chunks_exact(32) {
                        let (kind, keycode) = (event[0] & 0x7F, event[1]);
                        if kind != xproto::KEY_PRESS_EVENT && kind != xproto::KEY_RELEASE_EVENT {
                            continue;
                        }
                        let mut keysym = keymap.as_ref().and_then(|m| m.base_keysym(keycode));
                        if keysym.is_none() && !gate.active() {
                            keymap = Keymap::fetch(&control).ok();
                            keysym = keymap.as_ref().and_then(|m| m.base_keysym(keycode));
                        }
                        if let Some(keysym) = keysym {
                            on_event(keysym, kind == xproto::KEY_PRESS_EVENT, gate.active());
                        }
                    }
                }
            })
            .map_err(err)?;
        Ok(())
    }

    fn binding(&self) -> Option<String> {
        None
    }

    fn request_permission(&self) {}
}

/// The overlay pill: an override-redirect bar with an empty input shape, so
/// it never takes focus or a click. Colour says which state; the prototype
/// draws nothing else.
pub struct X11Pill {
    conn: Mutex<RustConnection>,
    window: u32,
}

const PILL_SIZE: (u16, u16) = (96, 8);
const PILL_RECORDING: u32 = 0x00E5_4B4B;
const PILL_WORKING: u32 = 0x0088_8888;

impl X11Pill {
    fn new() -> Result<Self, String> {
        let (conn, screen) = connect()?;
        let root = &conn.setup().roots[screen];
        let window = conn.generate_id().map_err(err)?;
        let x = (root.width_in_pixels.saturating_sub(PILL_SIZE.0) / 2) as i16;
        let y = root.height_in_pixels.saturating_sub(PILL_SIZE.1 + 48) as i16;
        conn.create_window(
            0,
            window,
            root.root,
            x,
            y,
            PILL_SIZE.0,
            PILL_SIZE.1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(PILL_RECORDING)
                .border_pixel(0),
        )
        .map_err(err)?;
        if conn
            .extension_information(shape::X11_EXTENSION_NAME)
            .map_err(err)?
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
            .map_err(err)?;
        }
        conn.flush().map_err(err)?;
        Ok(X11Pill {
            conn: Mutex::new(conn),
            window,
        })
    }
}

impl Pill for X11Pill {
    fn show(&self, state: PillState) {
        let conn = self.conn.lock().unwrap();
        let colour = match state {
            PillState::Hidden => {
                let _ = conn.unmap_window(self.window);
                let _ = conn.flush();
                return;
            }
            PillState::Recording => PILL_RECORDING,
            PillState::Working => PILL_WORKING,
        };
        let _ = conn.change_window_attributes(
            self.window,
            &xproto::ChangeWindowAttributesAux::new().background_pixel(colour),
        );
        let _ = conn.map_window(self.window);
        let _ = conn.configure_window(
            self.window,
            &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE),
        );
        let _ = conn.clear_area(false, self.window, 0, 0, 0, 0);
        let _ = conn.flush();
        while let Ok(Some(_)) = conn.poll_for_event() {}
    }
}

pub fn create() -> Result<Platform, String> {
    let gate = Arc::new(InjectionGate::default());
    let pill: Option<Arc<dyn Pill>> = match X11Pill::new() {
        Ok(pill) => Some(Arc::new(pill)),
        Err(e) => {
            crate::warn!("no overlay pill: {e}");
            None
        }
    };
    Ok(Platform {
        capabilities: capabilities_for(Tier::Whole, true, None),
        keyboard: Arc::new(X11Keyboard::new(gate.clone())?),
        clipboard: Arc::new(X11Clipboard::new()?),
        focused_app: Arc::new(X11FocusedApp::new()?),
        hotkey_tap: Arc::new(X11HotkeyTap { gate }),
        pill,
        tray_ink_is_dark: false,
    })
}
