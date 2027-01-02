//! The Wayland tiers: the hotkey through the GlobalShortcuts portal, typing
//! and the paste chord through a RemoteDesktop session with a restore token,
//! and the clipboard through data-control or the Clipboard portal riding that
//! session (ADR 0007, ADR 0008).
//!
//! The grant is one fact across the adapters here: Cadent is usable only while
//! the shortcut is bound and, where the run's mechanisms need one, the input
//! session is live.

use super::datacontrol::{self, DataControlClipboard, HIDE_FROM_HISTORY, HIDE_VALUE, TEXT_MIMES};
use super::portal::{self as P, Options, Portal, Results};
use super::{capabilities_for, Clipboard, FocusedApp, HotkeyTap, KeyEvent, Keyboard, Paste, Platform, Tier};
use crate::keys::{keys_for, keysym_for_char, trigger_for};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::Message;
use zbus::{ObjectPath, OwnedVariant as OwnedValue, Variant as Value};

pub const DICTATE: &str = "dictate";
const DESCRIPTION: &str = "Dictate with Cadent";
const NO_REBIND: &str = "your desktop owns this shortcut; change it in your desktop's shortcut settings";

/// One shortcut the desktop is asked to bind: its id, what the desktop's
/// own list calls it, and the chord Cadent would like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub id: String,
    pub description: String,
    pub combo: String,
}
const TOKENS_FILENAME: &str = "portal-tokens.json";
const TOKEN_KEY: &str = "remote_desktop";
const HEALTH_TTL: Duration = Duration::from_secs(2);
const KEYBOARD_DEVICE: u32 = 1;
const PERSIST_UNTIL_REVOKED: u32 = 2;
const READ_TIMEOUT: Duration = Duration::from_secs(1);

/// `DATA_DIR/portal-tokens.json`: the RemoteDesktop restore token. Not in
/// `config.json`: an opaque credential has no place in a hand-edited file.
pub struct TokenStore {
    path: PathBuf,
    scope: &'static str,
}

const SCOPE_KEY: &str = "granted_for";
/// What an input session asks the desktop for. KDE honours a restore token
/// only for a session that asks for exactly what the token was granted for.
pub const KEYBOARD: &str = "keyboard";
pub const KEYBOARD_AND_CLIPBOARD: &str = "keyboard+clipboard";

impl TokenStore {
    pub fn new(data_dir: &Path, scope: &'static str) -> Self {
        TokenStore {
            path: data_dir.join(TOKENS_FILENAME),
            scope,
        }
    }

    pub fn get(&self) -> Option<String> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let raw: serde_json::Value = serde_json::from_str(&text).ok()?;
        if let Some(granted_for) = raw.get(SCOPE_KEY).and_then(|v| v.as_str()) {
            if granted_for != self.scope {
                crate::info!(
                    "portal: the saved grant was for {granted_for} and this run needs {}; the desktop has to be asked again",
                    self.scope
                );
                return None;
            }
        }
        raw.get(TOKEN_KEY)?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    pub fn put(&self, token: &str) {
        use std::os::unix::fs::OpenOptionsExt;
        let tmp = self.path.with_extension("json.tmp");
        let written = (|| -> std::io::Result<()> {
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?;
            file.write_all(
                serde_json::json!({ TOKEN_KEY: token, SCOPE_KEY: self.scope })
                    .to_string()
                    .as_bytes(),
            )?;
            std::fs::rename(&tmp, &self.path)
        })();
        if let Err(e) = written {
            crate::warn!("could not save the portal restore token: {e}");
        }
    }
}

fn object_path(path: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(path).map_err(|e| e.to_string())
}

/// Whether the desktop lists `id` with no key on it. KDE leaves a shortcut
/// that way when its bind dialog was closed unanswered: the action is
/// registered, nothing fires it, and asking to bind again raises no dialog.
fn listed_without_a_key(results: &Results, id: &str) -> bool {
    let Some(value) = results.get("shortcuts").and_then(|v| v.try_clone().ok()) else {
        return false;
    };
    let Ok(entries) = <Vec<(String, HashMap<String, OwnedValue>)>>::try_from(value) else {
        return false;
    };
    entries
        .iter()
        .any(|(listed, properties)| listed == id && P::text(properties, "trigger_description").is_none())
}

const KEYLESS_NOTICE: &str = "Cadent's shortcut has no key on this desktop, so nothing starts a dictation. Choose \"Ask my desktop\" in Cadent's tray menu, or set a key for Cadent in your desktop's shortcut settings.";

fn trigger_descriptions(results: &Results) -> HashMap<String, String> {
    let mut bound = HashMap::new();
    let Some(value) = results.get("shortcuts").and_then(|v| v.try_clone().ok()) else {
        return bound;
    };
    let Ok(entries) = <Vec<(String, HashMap<String, OwnedValue>)>>::try_from(value) else {
        return bound;
    };
    for (id, properties) in entries {
        if let Some(words) = P::text(&properties, "trigger_description") {
            bound.insert(id, words);
        }
    }
    bound
}

type ShortcutEvent = Arc<dyn Fn(&str, bool) + Send + Sync>;

#[derive(Default)]
struct InputState {
    shortcuts: Vec<Shortcut>,
    on_shortcut: Option<ShortcutEvent>,
    keyless: bool,
    told_keyless: bool,
    shortcuts_session: Option<String>,
    input_session: Option<String>,
    bindings: HashMap<String, String>,
    granted: bool,
    checked_at: Option<Instant>,
    refreshing: bool,
    recovering: HashSet<&'static str>,
}

pub struct PortalInput {
    portal: Arc<Portal>,
    tokens: TokenStore,
    needs_input: bool,
    clipboard: Option<Arc<PortalClipboard>>,
    state: Mutex<InputState>,
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(work);
}

impl PortalInput {
    fn new(
        portal: Arc<Portal>,
        tokens: TokenStore,
        needs_input: bool,
        clipboard: Option<Arc<PortalClipboard>>,
    ) -> Arc<Self> {
        let input = Arc::new(PortalInput {
            portal,
            tokens,
            needs_input,
            clipboard,
            state: Mutex::default(),
        });
        let weak = Arc::downgrade(&input);
        input
            .portal
            .on_signal(Box::new(move |interface, member, path, message| {
                if let Some(input) = weak.upgrade() {
                    input.on_signal(interface, member, path, message);
                }
            }));
        input
    }

    fn on_signal(self: &Arc<Self>, interface: &str, member: &str, path: &str, message: &Message) {
        if interface == P::GLOBAL_SHORTCUTS && (member == "Activated" || member == "Deactivated") {
            let Ok((_session, id, _time, _options)) =
                message
                    .body()
                    .deserialize::<(ObjectPath, String, u64, HashMap<String, OwnedValue>)>()
            else {
                return;
            };
            let callback = self.state.lock().unwrap().on_shortcut.clone();
            if std::env::var_os("CADENT_LOG_SHORTCUTS").is_some() {
                crate::info!("portal: {member} {id}");
            }
            if let Some(callback) = callback {
                callback(&id, member == "Activated");
            }
        } else if interface == P::SESSION_IFACE && member == "Closed" {
            let kind = {
                let state = self.state.lock().unwrap();
                if state.shortcuts_session.as_deref() == Some(path) {
                    "shortcuts"
                } else if state.input_session.as_deref() == Some(path) {
                    "input"
                } else {
                    return;
                }
            };
            self.on_closed(kind);
        }
    }

    /// Start listening for `combo`. Returns at once; the sessions are made on
    /// a worker thread.
    pub fn attach(self: &Arc<Self>, shortcuts: Vec<Shortcut>, on_shortcut: ShortcutEvent) {
        {
            let mut state = self.state.lock().unwrap();
            state.shortcuts = shortcuts;
            state.on_shortcut = Some(on_shortcut);
        }
        let input = self.clone();
        spawn("cadent-portal-attach", move || {
            let opened = (|| -> Result<(), String> {
                input.open_shortcuts()?;
                if input.needs_input && input.tokens.get().is_some() {
                    input.bind()?;
                    input.open_input()?;
                }
                Ok(())
            })();
            if let Err(e) = opened {
                crate::warn!("portal input could not start: {e}");
            }
            input.refresh();
        });
    }

    fn create_session(&self, interface: &str, handle: &str) -> Result<String, String> {
        let (code, results) = self.portal.bounded_request(interface, "CreateSession", |token| {
            let mut options: Options = HashMap::new();
            options.insert("handle_token", Value::from(token.to_string()));
            options.insert("session_handle_token", Value::from(handle.to_string()));
            (options,)
        })?;
        match (code, P::text(&results, "session_handle")) {
            (0, Some(session)) => Ok(session),
            _ => Err(format!("{interface}.CreateSession refused (response {code})")),
        }
    }

    fn open_shortcuts(&self) -> Result<(), String> {
        let handle = self.portal.new_token();
        let session = self.create_session(P::GLOBAL_SHORTCUTS, &handle)?;
        self.state.lock().unwrap().shortcuts_session = Some(session);
        Ok(())
    }

    /// Ask for the binding. On a desktop that already holds it, this answers
    /// without a dialog; otherwise the compositor shows its own.
    fn bind(self: &Arc<Self>) -> Result<(), String> {
        let (session, shortcuts) = {
            let state = self.state.lock().unwrap();
            (state.shortcuts_session.clone(), state.shortcuts.clone())
        };
        let Some(session) = session.filter(|_| !shortcuts.is_empty()) else {
            return Ok(());
        };
        let input = self.clone();
        self.portal.consent_request(
            P::GLOBAL_SHORTCUTS,
            "BindShortcuts",
            |token| {
                let wanted: Vec<(String, Options)> = shortcuts
                    .iter()
                    .map(|shortcut| {
                        let mut properties: Options = HashMap::new();
                        properties.insert("description", Value::from(shortcut.description.clone()));
                        properties.insert("preferred_trigger", Value::from(trigger_for(&shortcut.combo)));
                        (shortcut.id.clone(), properties)
                    })
                    .collect();
                let mut options: Options = HashMap::new();
                options.insert("handle_token", Value::from(token.to_string()));
                (
                    object_path(&session)
                        .expect("a session handle is a path")
                        .into_owned(),
                    wanted,
                    "",
                    options,
                )
            },
            move |code, results| {
                if code != 0 {
                    crate::info!("the shortcut binding was not granted (response {code})");
                    return;
                }
                let bound = trigger_descriptions(&results);
                crate::info!("portal: shortcuts bound: {bound:?}");
                input.note_keyless(listed_without_a_key(&results, DICTATE));
                {
                    let mut state = input.state.lock().unwrap();
                    state.bindings = bound;
                    state.recovering.remove("shortcuts");
                }
                input.refresh();
            },
        )
    }

    fn open_input(self: &Arc<Self>) -> Result<(), String> {
        let handle = self.portal.new_token();
        let session = self.create_session(P::REMOTE_DESKTOP, &handle)?;
        let restore = self.tokens.get();
        let (code, _) = self
            .portal
            .bounded_request(P::REMOTE_DESKTOP, "SelectDevices", |token| {
                let mut options: Options = HashMap::new();
                options.insert("handle_token", Value::from(token.to_string()));
                options.insert("types", Value::from(KEYBOARD_DEVICE));
                options.insert("persist_mode", Value::from(PERSIST_UNTIL_REVOKED));
                if let Some(restore) = restore.clone() {
                    options.insert("restore_token", Value::from(restore));
                }
                (
                    object_path(&session)
                        .expect("a session handle is a path")
                        .into_owned(),
                    options,
                )
            })?;
        if code != 0 {
            return Err(format!("SelectDevices refused (response {code})"));
        }
        if let Some(clipboard) = &self.clipboard {
            clipboard.request(&session)?;
        }
        let input = self.clone();
        let started = session.clone();
        self.portal.consent_request(
            P::REMOTE_DESKTOP,
            "Start",
            |token| {
                let mut options: Options = HashMap::new();
                options.insert("handle_token", Value::from(token.to_string()));
                (
                    object_path(&session)
                        .expect("a session handle is a path")
                        .into_owned(),
                    "",
                    options,
                )
            },
            move |code, results| {
                if code != 0 {
                    crate::info!("the input session was not granted (response {code})");
                    return;
                }
                if let Some(token) = P::text(&results, "restore_token") {
                    input.tokens.put(&token);
                }
                crate::info!(
                    "portal: input session started (restore token {})",
                    if P::text(&results, "restore_token").is_some() {
                        "saved"
                    } else {
                        "not offered"
                    }
                );
                {
                    let mut state = input.state.lock().unwrap();
                    state.input_session = Some(started);
                    state.recovering.remove("input");
                }
                input.refresh();
            },
        )
    }

    pub fn input_session(&self) -> Option<String> {
        self.state.lock().unwrap().input_session.clone()
    }

    /// `(keysym, pressed)` in order. False when there is no live session or
    /// the portal does not answer in time: the rung fails, it never raises.
    pub fn send_keysyms(&self, presses: &[(u32, bool)]) -> bool {
        let Some(session) = self.input_session() else {
            return false;
        };
        let Ok(path) = object_path(&session) else {
            return false;
        };
        for (keysym, pressed) in presses {
            let options: Options = HashMap::new();
            let body = (&path, options, *keysym as i32, u32::from(*pressed));
            if let Err(e) = self.portal.call(P::REMOTE_DESKTOP, "NotifyKeyboardKeysym", &body) {
                crate::warn!("typing through the portal failed: {e}");
                return false;
            }
        }
        true
    }

    /// Raise whichever dialogs are still owed. Fire-and-forget, and never
    /// retried on its own: a denial leaves the menu item for the user.
    pub fn request_permission(self: &Arc<Self>) {
        let input = self.clone();
        spawn("cadent-portal-grant", move || {
            let asked = (|| -> Result<(), String> {
                let (have_shortcuts, have_input) = {
                    let state = input.state.lock().unwrap();
                    (state.shortcuts_session.is_some(), state.input_session.is_some())
                };
                if !have_shortcuts {
                    input.open_shortcuts()?;
                }
                if input.state.lock().unwrap().keyless {
                    input.configure()?;
                } else {
                    input.bind()?;
                }
                if input.needs_input && !have_input {
                    input.open_input()?;
                }
                Ok(())
            })();
            if let Err(e) = asked {
                crate::warn!("the portal permission request failed: {e}");
            }
        });
    }

    /// Say once that the shortcut is registered with no key, and remember it
    /// so the next "Ask my desktop" opens the desktop's own shortcut editor.
    fn note_keyless(&self, keyless: bool) {
        let tell = {
            let mut state = self.state.lock().unwrap();
            state.keyless = keyless;
            let tell = keyless && !state.told_keyless;
            state.told_keyless |= keyless;
            tell
        };
        if tell {
            crate::warn!("portal: the desktop lists Cadent's shortcut with no key");
            super::linux::notify("Cadent", KEYLESS_NOTICE, true);
        }
    }

    /// Open the desktop's own editor for Cadent's shortcuts (GlobalShortcuts
    /// version 2). It is the one request that gets a keyless shortcut a key:
    /// a second `BindShortcuts` is answered at once, with no dialog.
    fn configure(&self) -> Result<(), String> {
        let session = self
            .state
            .lock()
            .unwrap()
            .shortcuts_session
            .clone()
            .ok_or("no shortcuts session")?;
        let options: Options = HashMap::new();
        self.portal
            .call(
                P::GLOBAL_SHORTCUTS,
                "ConfigureShortcuts",
                &(object_path(&session)?, "", options),
            )
            .map(|_| crate::info!("portal: asked the desktop to open its shortcut editor"))
    }

    /// The last health reading; a stale one starts a refresh. Never blocks.
    pub fn granted(self: &Arc<Self>) -> bool {
        let mut state = self.state.lock().unwrap();
        let stale = state
            .checked_at
            .map(|t| t.elapsed() >= HEALTH_TTL)
            .unwrap_or(true);
        if stale && !state.refreshing {
            state.refreshing = true;
            let input = self.clone();
            spawn("cadent-portal-health", move || input.refresh());
        }
        state.granted
    }

    /// The honest health check: the desktop lists our shortcut, and the input
    /// session the run needs is live. Never the listener's own flag.
    fn refresh(&self) {
        let (session, have_input) = {
            let mut state = self.state.lock().unwrap();
            state.refreshing = true;
            (
                state.shortcuts_session.clone(),
                state.input_session.is_some() || !self.needs_input,
            )
        };
        let mut granted = false;
        let mut listed = None;
        if let (Some(session), true) = (session, have_input) {
            let outcome = self
                .portal
                .bounded_request(P::GLOBAL_SHORTCUTS, "ListShortcuts", |token| {
                    let mut options: Options = HashMap::new();
                    options.insert("handle_token", Value::from(token.to_string()));
                    (
                        object_path(&session)
                            .expect("a session handle is a path")
                            .into_owned(),
                        options,
                    )
                });
            match outcome {
                Ok((_, results)) => {
                    let bound = trigger_descriptions(&results);
                    self.note_keyless(listed_without_a_key(&results, DICTATE));
                    granted = bound.contains_key(DICTATE);
                    listed = Some(bound);
                }
                Err(e) => crate::info!("portal health check failed: {e}"),
            }
        }
        let mut state = self.state.lock().unwrap();
        if let Some(bound) = listed {
            state.bindings = bound;
        }
        if state.granted != granted {
            crate::info!(
                "portal: permission {}",
                if granted { "granted" } else { "not granted" }
            );
        }
        state.granted = granted;
        state.checked_at = Some(Instant::now());
        state.refreshing = false;
    }

    /// A dead session is recovered once, silently, on the restore token; a
    /// second death is admitted and `granted()` goes false.
    fn on_closed(self: &Arc<Self>, kind: &'static str) {
        {
            let mut state = self.state.lock().unwrap();
            if kind == "shortcuts" {
                state.shortcuts_session = None;
            } else {
                state.input_session = None;
            }
            state.granted = false;
            if state.recovering.contains(kind) || state.on_shortcut.is_none() {
                crate::warn!("the {kind} session closed again; leaving it closed");
                return;
            }
            state.recovering.insert(kind);
        }
        crate::warn!("the {kind} session closed; recovering it once");
        let input = self.clone();
        spawn("cadent-portal-recover", move || {
            let recovered = if kind == "shortcuts" {
                input.open_shortcuts().and_then(|()| input.bind())
            } else {
                input.open_input()
            };
            if let Err(e) = recovered {
                crate::warn!("could not recover the {kind} session: {e}");
            }
        });
    }

    pub fn binding(&self) -> Option<String> {
        self.state.lock().unwrap().bindings.get(DICTATE).cloned()
    }
}

type SessionLookup = Arc<dyn Fn() -> Option<String> + Send + Sync>;

#[derive(Default)]
struct PortalClipState {
    seq: u64,
    mimes: Vec<String>,
    own: Option<String>,
    wired: bool,
}

/// The clipboard through the Clipboard portal, riding the RemoteDesktop
/// session: what gives GNOME its paste rung. Only changes by someone else are
/// counted, so Cadent's own write never reads as a foreign one.
pub struct PortalClipboard {
    portal: Arc<Portal>,
    session: Mutex<Option<SessionLookup>>,
    state: Mutex<PortalClipState>,
}

impl PortalClipboard {
    fn new(portal: Arc<Portal>) -> Arc<Self> {
        Arc::new(PortalClipboard {
            portal,
            session: Mutex::new(None),
            state: Mutex::default(),
        })
    }

    fn live_session(&self) -> Option<String> {
        self.session.lock().unwrap().as_ref().and_then(|f| f())
    }

    /// Ask for the clipboard on `session`, before it is started.
    fn request(self: &Arc<Self>, session: &str) -> Result<(), String> {
        let options: Options = HashMap::new();
        self.portal.call(
            P::CLIPBOARD,
            "RequestClipboard",
            &(object_path(session)?, options),
        )?;
        let mut state = self.state.lock().unwrap();
        if !state.wired {
            state.wired = true;
            let weak = Arc::downgrade(self);
            self.portal
                .on_signal(Box::new(move |interface, member, _path, message| {
                    if interface != P::CLIPBOARD {
                        return;
                    }
                    let Some(clipboard) = weak.upgrade() else { return };
                    match member {
                        "SelectionOwnerChanged" => clipboard.on_owner(message),
                        "SelectionTransfer" => clipboard.on_transfer(message),
                        _ => {}
                    }
                }));
        }
        Ok(())
    }

    fn on_owner(&self, message: &Message) {
        let Ok((_session, options)) = message
            .body()
            .deserialize::<(ObjectPath, HashMap<String, OwnedValue>)>()
        else {
            return;
        };
        let ours = options
            .get("session_is_owner")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if ours {
            return;
        }
        let mimes = options
            .get("mime_types")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| <Vec<String>>::try_from(v).ok())
            .unwrap_or_default();
        let mut state = self.state.lock().unwrap();
        state.seq += 1;
        state.mimes = mimes;
        state.own = None;
    }

    fn on_transfer(self: &Arc<Self>, message: &Message) {
        let body = message.body();
        let Ok((session, mime, serial)) = body.deserialize::<(ObjectPath, String, u32)>() else {
            return;
        };
        let (clipboard, session) = (self.clone(), session.to_string());
        spawn("cadent-portal-clipboard", move || {
            clipboard.answer(&session, &mime, serial)
        });
    }

    fn pipe(&self, reply: Result<Message, String>) -> Result<std::fs::File, String> {
        let fd = reply?
            .body()
            .deserialize::<zbus::OwnedFd>()
            .map_err(|e| format!("the portal sent no pipe: {e}"))?;
        Ok(std::fs::File::from(std::os::fd::OwnedFd::from(fd)))
    }

    fn answer(&self, session: &str, mime: &str, serial: u32) {
        let text = self.state.lock().unwrap().own.clone();
        let Ok(path) = object_path(session) else { return };
        let mut ok = false;
        if let Some(text) = text {
            match self.pipe(self.portal.call(P::CLIPBOARD, "SelectionWrite", &(&path, serial))) {
                Ok(mut file) => {
                    let data = if mime == HIDE_FROM_HISTORY {
                        HIDE_VALUE
                    } else {
                        text.as_bytes()
                    };
                    ok = file.write_all(data).is_ok();
                }
                Err(e) => crate::warn!("could not hand the clipboard to the portal: {e}"),
            }
        }
        if let Err(e) = self
            .portal
            .call(P::CLIPBOARD, "SelectionWriteDone", &(&path, serial, ok))
        {
            crate::warn!("could not finish the clipboard transfer: {e}");
        }
    }
}

fn read_with_timeout(mut file: std::fs::File, timeout: Duration) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    spawn("cadent-clipboard-read", move || {
        let mut data = Vec::new();
        let _ = tx.send(file.read_to_end(&mut data).ok().map(|_| data));
    });
    rx.recv_timeout(timeout).ok().flatten()
}

impl Clipboard for PortalClipboard {
    fn get_text(&self) -> Option<String> {
        let (own, mimes) = {
            let state = self.state.lock().unwrap();
            (state.own.clone(), state.mimes.clone())
        };
        if own.is_some() {
            return own;
        }
        let session = self.live_session()?;
        let mime = TEXT_MIMES
            .iter()
            .find(|m| mimes.iter().any(|have| have == *m))
            .unwrap_or(&TEXT_MIMES[0]);
        let file = self
            .pipe(self.portal.call(
                P::CLIPBOARD,
                "SelectionRead",
                &(object_path(&session).ok()?, *mime),
            ))
            .ok()?;
        read_with_timeout(file, READ_TIMEOUT).map(|data| String::from_utf8_lossy(&data).into_owned())
    }

    fn set_text(&self, text: &str, exclude_from_history: bool) -> Result<(), String> {
        let session = self
            .live_session()
            .ok_or("no input session to own the clipboard on")?;
        let mut mimes: Vec<&str> = TEXT_MIMES.to_vec();
        if exclude_from_history {
            mimes.push(HIDE_FROM_HISTORY);
        }
        self.state.lock().unwrap().own = Some(text.to_string());
        let mut options: Options = HashMap::new();
        options.insert("mime_types", Value::from(mimes));
        self.portal
            .call(P::CLIPBOARD, "SetSelection", &(object_path(&session)?, options))
            .map(|_| ())
    }

    fn sequence_number(&self) -> u64 {
        self.state.lock().unwrap().seq
    }
}

/// Typing and chords through the compositor's virtual keyboard where it
/// offers one, which needs no grant, and as RemoteDesktop keysyms on the
/// input session beneath it (ADR 0007).
struct PortalKeyboard {
    grants: Option<Arc<PortalInput>>,
    virtual_keyboard: Option<super::virtual_keyboard::VirtualKeyboard>,
}

impl Keyboard for PortalKeyboard {
    fn send_text(&self, text: &str) -> Result<bool, String> {
        if let Some(keyboard) = &self.virtual_keyboard {
            match keyboard.send_text(text) {
                Ok(()) => return Ok(true),
                Err(e) => crate::warn!("typing through the virtual keyboard failed: {e}"),
            }
        }
        let Some(grants) = &self.grants else {
            return Ok(false);
        };
        let mut presses = Vec::with_capacity(text.len() * 2);
        for c in text.chars() {
            let keysym = keysym_for_char(c);
            presses.push((keysym, true));
            presses.push((keysym, false));
        }
        Ok(grants.send_keysyms(&presses))
    }

    fn send_chord(&self, keys: &[u32]) -> Result<(), String> {
        if let Some(keyboard) = &self.virtual_keyboard {
            match keyboard.send_chord(keys) {
                Ok(()) => return Ok(()),
                Err(e) => crate::warn!("the chord could not be sent through the virtual keyboard: {e}"),
            }
        }
        let Some(grants) = &self.grants else { return Ok(()) };
        let mut presses: Vec<(u32, bool)> = keys.iter().map(|k| (*k, true)).collect();
        presses.extend(keys.iter().rev().map(|k| (*k, false)));
        if grants.send_keysyms(&presses) {
            Ok(())
        } else {
            Err("the input session did not take the chord".into())
        }
    }

    fn modifiers_down(&self) -> bool {
        false
    }
}

/// A clipboard that holds text in this process only: the seam stays harmless
/// on a run whose ladder has no paste rung.
#[derive(Default)]
struct MemoryClipboard {
    text: Mutex<(Option<String>, u64)>,
}

impl Clipboard for MemoryClipboard {
    fn get_text(&self) -> Option<String> {
        self.text.lock().unwrap().0.clone()
    }

    fn set_text(&self, text: &str, _exclude_from_history: bool) -> Result<(), String> {
        let mut held = self.text.lock().unwrap();
        held.0 = Some(text.to_string());
        held.1 += 1;
        Ok(())
    }

    fn sequence_number(&self) -> u64 {
        self.text.lock().unwrap().1
    }
}

/// The focused app is the compositor's app id where Plasma offers its
/// window-management protocol to this client, and `unknown` elsewhere: Wayland
/// has no portal for it. Per-app overrides only match where it is known.
struct PortalFocusedApp {
    grants: Option<Arc<PortalInput>>,
    windows: Option<super::plasma_windows::PlasmaWindows>,
    index: super::desktop_files::DesktopIndex,
}

impl FocusedApp for PortalFocusedApp {
    fn name(&self) -> String {
        self.windows
            .as_ref()
            .and_then(|windows| windows.focused_app_id())
            .unwrap_or_else(|| "unknown".into())
    }

    fn permission_granted(&self) -> bool {
        self.grants.as_ref().map(|g| g.granted()).unwrap_or(true)
    }

    /// Installed applications, not running ones: the list is plain XDG
    /// lookup, so every tier has it, whatever the compositor tells.
    fn running_apps(&self) -> Vec<(String, String)> {
        self.index.installed()
    }
}

/// GlobalShortcuts: the chord bound through the portal, and the keysym events
/// it stands for synthesized from `Activated` and `Deactivated`, so the chord
/// state machine runs unchanged.
struct PortalHotkeyTap {
    grants: Option<Arc<PortalInput>>,
    also: Mutex<Vec<Shortcut>>,
}

impl HotkeyTap for PortalHotkeyTap {
    fn start(&self, combo: &str, on_event: KeyEvent) -> Result<(), String> {
        let Some(grants) = &self.grants else {
            return Err("this desktop has no GlobalShortcuts portal; the hotkey is off".into());
        };
        let mut shortcuts = vec![Shortcut {
            id: DICTATE.into(),
            description: DESCRIPTION.into(),
            combo: combo.to_string(),
        }];
        shortcuts.extend(self.also.lock().unwrap().iter().cloned());
        let mut keys = HashMap::new();
        for shortcut in &shortcuts {
            keys.insert(shortcut.id.clone(), keys_for(&shortcut.combo)?);
        }
        grants.attach(
            shortcuts,
            Arc::new(move |id: &str, down: bool| {
                let Some(keys) = keys.get(id) else { return };
                if down {
                    keys.iter().for_each(|k| on_event(*k, true, false));
                } else {
                    keys.iter().rev().for_each(|k| on_event(*k, false, false));
                }
            }),
        );
        Ok(())
    }

    fn watch_also(&self, id: &'static str, description: &'static str, combo: &str) {
        let mut also = self.also.lock().unwrap();
        also.retain(|shortcut| shortcut.id != id);
        also.push(Shortcut {
            id: id.into(),
            description: description.into(),
            combo: combo.to_string(),
        });
    }

    /// The compositor owns the binding (ADR 0008): the chord in `config.json`
    /// is only what Cadent asked for the first time.
    fn rebind(&self, _combo: &str) -> Result<(), String> {
        Err(NO_REBIND.into())
    }

    fn binding(&self) -> Option<String> {
        self.grants.as_ref().and_then(|g| g.binding())
    }

    fn request_permission(&self) {
        if let Some(grants) = &self.grants {
            grants.request_permission();
        }
    }
}

/// What this run pastes with, fixed at startup from what the compositor and
/// the portals offer: data-control where the compositor lists it (KWin,
/// wlroots), else the Clipboard portal, else no paste rung.
pub fn choose_paste(probe: &datacontrol::Probe, clipboard_portal: impl FnOnce() -> bool) -> Option<Paste> {
    match std::env::var("CADENT_PASTE").as_deref() {
        Ok("portal") => return Some(Paste::Portal),
        Ok("data-control") => return Some(Paste::DataControl),
        Ok("none") => return None,
        _ => {}
    }
    if probe.data_control {
        Some(Paste::DataControl)
    } else if clipboard_portal() {
        Some(Paste::Portal)
    } else {
        None
    }
}

pub fn create(
    portal: Arc<Portal>,
    data_dir: &Path,
    tier: Tier,
    tray_ink_is_dark: bool,
) -> Result<Platform, String> {
    let hotkey_available = portal.has_interface(P::GLOBAL_SHORTCUTS);
    let probe = datacontrol::probe();
    let paste = choose_paste(&probe, || portal.has_interface(P::CLIPBOARD));
    let remote_desktop = portal.has_interface(P::REMOTE_DESKTOP);
    crate::info!(
        "platform: hotkey portal {hotkey_available}, remote desktop {remote_desktop}, paste {paste:?}, compositor offers data-control {} virtual-keyboard {}",
        probe.data_control, probe.virtual_keyboard
    );
    let virtual_keyboard = probe
        .virtual_keyboard
        .then(super::virtual_keyboard::VirtualKeyboard::connect)
        .flatten();
    if virtual_keyboard.is_some() {
        crate::info!("platform: typing through the compositor's virtual keyboard");
    }
    let mut capabilities = capabilities_for(tier, hotkey_available, paste);
    if !remote_desktop && virtual_keyboard.is_none() {
        capabilities
            .notes
            .push("This desktop has no RemoteDesktop portal, so Cadent cannot type or paste here.".into());
    }
    let portal_clipboard = (paste == Some(Paste::Portal)).then(|| PortalClipboard::new(portal.clone()));
    let grants = PortalInput::new(
        portal,
        TokenStore::new(
            data_dir,
            if portal_clipboard.is_some() {
                KEYBOARD_AND_CLIPBOARD
            } else {
                KEYBOARD
            },
        ),
        remote_desktop,
        portal_clipboard.clone(),
    );
    if let Some(clipboard) = &portal_clipboard {
        let weak = Arc::downgrade(&grants);
        *clipboard.session.lock().unwrap() =
            Some(Arc::new(move || weak.upgrade().and_then(|g| g.input_session())));
    }
    let clipboard: Arc<dyn Clipboard> = match paste {
        Some(Paste::DataControl) => Arc::new(DataControlClipboard::connect()?),
        Some(Paste::Portal) => portal_clipboard.expect("made above"),
        None => Arc::new(MemoryClipboard::default()),
    };
    let grants = hotkey_available.then_some(grants);
    let windows = super::plasma_windows::PlasmaWindows::connect();
    crate::info!(
        "platform: focused app {}",
        if windows.is_some() {
            "from the compositor"
        } else {
            "unknown: the compositor does not offer its window list to this client"
        }
    );
    Ok(Platform {
        capabilities,
        keyboard: Arc::new(PortalKeyboard {
            grants: grants.clone(),
            virtual_keyboard,
        }),
        clipboard,
        focused_app: Arc::new(PortalFocusedApp {
            grants: grants.clone(),
            windows,
            index: super::desktop_files::DesktopIndex::from_environment(),
        }),
        hotkey_tap: Arc::new(PortalHotkeyTap {
            grants,
            also: Mutex::default(),
        }),
        pill: None,
        tray_ink_is_dark,
    })
}

/// A RemoteDesktop session with a keyboard and nothing else, for a test
/// driver. It waits for the desktop's answer, which is a dialog unless the
/// app id was granted this before.
pub fn driver_session() -> Result<Arc<PortalInput>, String> {
    let portal = Portal::connect()?;
    let scratch = std::env::temp_dir().join(format!("cadent-driver-{}", std::process::id()));
    let input = PortalInput::new(portal, TokenStore::new(&scratch, KEYBOARD), true, None);
    input.open_input()?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while input.input_session().is_none() {
        if Instant::now() > deadline {
            return Err("the input session was not granted in time".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_dir_all(&scratch);
    Ok(input)
}

/// `cadent press-keys <chord> <hold-ms>`: holds a chord through a RemoteDesktop
/// session of its own. A test driver: it is how a hold of the real hotkey is
/// produced on a session with nobody at the keyboard.
pub fn press_keys(combo: &str, hold: Duration) -> i32 {
    let outcome = (|| -> Result<(), String> {
        let portal = Portal::connect()?;
        let scratch = std::env::temp_dir().join(format!("cadent-press-keys-{}", std::process::id()));
        let input = PortalInput::new(portal, TokenStore::new(&scratch, KEYBOARD), true, None);
        input.open_input()?;
        let deadline = Instant::now() + Duration::from_secs(60);
        while input.input_session().is_none() {
            if Instant::now() > deadline {
                return Err("the input session was not granted in time".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&scratch);
        let keys = match combo.strip_prefix("0x") {
            Some(hex) => vec![u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?],
            None => keys_for(combo)?,
        };
        let down: Vec<(u32, bool)> = keys.iter().map(|k| (*k, true)).collect();
        let up: Vec<(u32, bool)> = keys.iter().rev().map(|k| (*k, false)).collect();
        if !input.send_keysyms(&down) {
            return Err("the chord was not pressed".into());
        }
        std::thread::sleep(hold);
        if !input.send_keysyms(&up) {
            return Err("the chord was not released".into());
        }
        Ok(())
    })();
    match outcome {
        Ok(()) => {
            println!("pressed {combo} for {} ms", hold.as_millis());
            0
        }
        Err(e) => {
            eprintln!("press-keys: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_offered_only_to_a_session_that_asks_for_what_it_was_granted_for() {
        let dir = std::env::temp_dir().join(format!("cadent-tokens-{}", std::process::id()));
        let keyboard = TokenStore::new(&dir, KEYBOARD);
        assert_eq!(keyboard.get(), None);
        keyboard.put("abc");
        assert_eq!(keyboard.get().as_deref(), Some("abc"));
        assert_eq!(TokenStore::new(&dir, KEYBOARD_AND_CLIPBOARD).get(), None);
        std::fs::write(
            dir.join(TOKENS_FILENAME),
            r#"{"remote_desktop": "from today's app"}"#,
        )
        .unwrap();
        assert_eq!(
            TokenStore::new(&dir, KEYBOARD_AND_CLIPBOARD).get().as_deref(),
            Some("from today's app")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
