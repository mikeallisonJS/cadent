//! `cadent live`: a guarded pair of hands for a live Plasma session. A test
//! driver, not part of the app.
//!
//! It reads commands on standard input and answers on standard output. It
//! presses keys through a RemoteDesktop session of its own, and only when two
//! things hold: the session had been untouched for as long as the last `idle`
//! command asked, and at the instant of the press the focused window is the
//! one the last `expect` named. It watches the compositor's window list to
//! know that, and to say which window is whose parent and which is on top.
//!
//! It prints the title of a window only if the window is this app's or the
//! portal's. Every other window is counted and never described.
//!
//! ```text
//! idle 120            wait until nobody has touched the session for 120 s
//! mark                remember which windows exist now
//! windows             this app's and the portal's windows, bottom to top
//! expect APP [WORDS]  the focused window must have this app id and these words in its title
//! expect-new APP      the same, and it must have appeared since `mark`
//! input               open the RemoteDesktop session the keys go through
//! key CHORD [MS]      press a chord (`<ctrl>+space`, `tab`, `return`, `0xff1b`), held MS
//! quit
//! ```

use super::portal_input::driver_session;
use crate::keys::keys_for;
use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::{
    self, OrgKdePlasmaWindow,
};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::{
    self, OrgKdePlasmaWindowManagement,
};

const PORTAL_APP: &str = "org.freedesktop.impl.portal.desktop.kde";
const OWN_INPUT: Duration = Duration::from_millis(600);
const STATE_ACTIVE: u32 = 1;

#[derive(Default, Clone)]
struct Seen {
    uuid: String,
    app_id: String,
    title: String,
    active: bool,
    parent: Option<ObjectId>,
}

#[derive(Default)]
struct World {
    windows: HashMap<ObjectId, Seen>,
    stacking: Vec<String>,
    idle: bool,
    touched_by_someone: bool,
    own_input_until: Option<Instant>,
}

type Shared = Arc<(Mutex<World>, Condvar)>;

struct State {
    world: Shared,
}

macro_rules! ignore {
    ($proxy:ty, $data:ty) => {
        impl Dispatch<$proxy, $data> for State {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &$data,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    };
}
ignore!(WlRegistry, GlobalListContents);
ignore!(WlSeat, ());
ignore!(ExtIdleNotifierV1, ());

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let (lock, changed) = &*state.world;
        let mut world = lock.lock().unwrap();
        match event {
            ext_idle_notification_v1::Event::Idled => world.idle = true,
            ext_idle_notification_v1::Event::Resumed => {
                world.idle = false;
                let ours = world.own_input_until.is_some_and(|until| Instant::now() < until);
                if !ours {
                    world.touched_by_someone = true;
                }
            }
            _ => {}
        }
        changed.notify_all();
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } => {
                let window = manager.get_window_by_uuid(uuid.clone(), queue, ());
                let seen = Seen {
                    uuid,
                    ..Seen::default()
                };
                state.world.0.lock().unwrap().windows.insert(window.id(), seen);
            }
            org_kde_plasma_window_management::Event::StackingOrderUuidChanged { uuids } => {
                state.world.0.lock().unwrap().stacking = uuids
                    .split(';')
                    .filter(|u| !u.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, ()> for State {
    fn event(
        state: &mut Self,
        window: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut world = state.world.0.lock().unwrap();
        if let org_kde_plasma_window::Event::Unmapped = event {
            world.windows.remove(&window.id());
            window.destroy();
            return;
        }
        let Some(seen) = world.windows.get_mut(&window.id()) else {
            return;
        };
        match event {
            org_kde_plasma_window::Event::AppIdChanged { app_id } => seen.app_id = app_id,
            org_kde_plasma_window::Event::TitleChanged { title } => seen.title = title,
            org_kde_plasma_window::Event::StateChanged { flags } => seen.active = flags & STATE_ACTIVE != 0,
            org_kde_plasma_window::Event::ParentWindow { parent } => seen.parent = parent.map(|p| p.id()),
            _ => {}
        }
    }
}

struct Expectation {
    app_id: String,
    words: String,
    only_new: bool,
}

fn describable(seen: &Seen, own_app: &str) -> bool {
    seen.app_id.starts_with(own_app) || seen.app_id == PORTAL_APP
}

fn matches(seen: &Seen, expectation: &Expectation, marked: &HashSet<String>) -> bool {
    seen.app_id == expectation.app_id
        && seen
            .title
            .to_lowercase()
            .contains(&expectation.words.to_lowercase())
        && !(expectation.only_new && marked.contains(&seen.uuid))
}

fn keysyms(chord: &str) -> Result<Vec<u32>, String> {
    if let Some(hex) = chord.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16)
            .map(|k| vec![k])
            .map_err(|e| e.to_string());
    }
    let named = chord
        .replace("return", "0xff0d")
        .replace("escape", "0xff1b")
        .replace("tab", "0xff09")
        .replace("down", "0xff54")
        .replace("up", "0xff52");
    let mut keys = Vec::new();
    for part in named.split('+') {
        match part.strip_prefix("0x") {
            Some(hex) => keys.push(u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?),
            None => keys.extend(keys_for(part)?),
        }
    }
    Ok(keys)
}

pub fn run() -> i32 {
    let own_app = super::portal::APP_ID;
    let Ok(conn) = Connection::connect_to_env() else {
        eprintln!("live: no Wayland session");
        return 1;
    };
    let Ok((globals, mut events)) = registry_queue_init::<State>(&conn) else {
        return 1;
    };
    let queue = events.handle();
    let world: Shared = Arc::default();
    let mut state = State { world: world.clone() };
    let manager: Option<OrgKdePlasmaWindowManagement> = globals.bind(&queue, 13..=16, ()).ok();
    let notifier: Option<ExtIdleNotifierV1> = globals.bind(&queue, 1..=1, ()).ok();
    let seat: Option<WlSeat> = globals.bind(&queue, 1..=1, ()).ok();
    println!(
        "live: window list {}, idle notifier {}",
        if manager.is_some() {
            "offered"
        } else {
            "not offered"
        },
        if notifier.is_some() {
            "offered"
        } else {
            "not offered"
        }
    );
    let _ = events.roundtrip(&mut state);
    let _ = events.roundtrip(&mut state);
    let _ = std::thread::Builder::new()
        .name("live-wayland".into())
        .spawn(move || while events.blocking_dispatch(&mut state).is_ok() {});

    let mut gate_open = false;
    let mut expectation: Option<Expectation> = None;
    let mut marked: HashSet<String> = HashSet::new();
    let mut input = None;
    let mut watch: Option<ExtIdleNotificationV1> = None;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let mut words = line.split_whitespace();
        let Some(command) = words.next() else { continue };
        let rest: Vec<&str> = words.collect();
        match command {
            "quit" => break,
            "idle" => {
                let seconds: u64 = rest.first().and_then(|v| v.parse().ok()).unwrap_or(120);
                let (Some(notifier), Some(seat)) = (&notifier, &seat) else {
                    println!("idle: the compositor has no idle notifier; nothing will be sent");
                    continue;
                };
                if let Some(old) = watch.take() {
                    old.destroy();
                }
                {
                    let mut w = world.0.lock().unwrap();
                    w.idle = false;
                    w.touched_by_someone = false;
                }
                watch = Some(notifier.get_idle_notification((seconds * 1000) as u32, seat, &queue, ()));
                let _ = conn.flush();
                let started = Instant::now();
                let (lock, changed) = &*world;
                let mut w = lock.lock().unwrap();
                while !w.idle {
                    w = changed.wait_timeout(w, Duration::from_secs(5)).unwrap().0;
                }
                gate_open = true;
                println!(
                    "idle: untouched for {seconds} s (waited {:.0} s)",
                    started.elapsed().as_secs_f64()
                );
            }
            "mark" => {
                marked = world
                    .0
                    .lock()
                    .unwrap()
                    .windows
                    .values()
                    .map(|s| s.uuid.clone())
                    .collect();
                println!("mark: {} windows", marked.len());
            }
            "windows" => {
                let w = world.0.lock().unwrap();
                let position = |uuid: &str| w.stacking.iter().position(|u| u == uuid);
                let mut shown: Vec<&Seen> = w.windows.values().filter(|s| describable(s, own_app)).collect();
                shown.sort_by_key(|s| position(&s.uuid));
                let others = w.windows.len() - shown.len();
                let foreign_active = w.windows.values().any(|s| s.active && !describable(s, own_app));
                println!(
                    "windows: {} of other apps (one of them focused: {foreign_active})",
                    others
                );
                for seen in shown {
                    let parent = seen
                        .parent
                        .as_ref()
                        .and_then(|id| w.windows.get(id))
                        .map(|p| format!("{} {:?}", p.app_id, p.title));
                    println!(
                        "  {} {:?} {}{}stack {:?} of {} parent {:?}",
                        seen.app_id,
                        seen.title,
                        if seen.active { "FOCUSED " } else { "" },
                        if marked.contains(&seen.uuid) { "" } else { "new " },
                        position(&seen.uuid),
                        w.stacking.len(),
                        parent
                    );
                }
            }
            "expect" | "expect-new" => {
                let Some(app_id) = rest.first() else { continue };
                let wanted = Expectation {
                    app_id: (*app_id).replace("@app", own_app).replace("@portal", PORTAL_APP),
                    words: rest[1..].join(" "),
                    only_new: command == "expect-new",
                };
                println!(
                    "expect: {} {:?}{}",
                    wanted.app_id,
                    wanted.words,
                    if wanted.only_new { " (new)" } else { "" }
                );
                expectation = Some(wanted);
            }
            "input" => match driver_session() {
                Ok(session) => {
                    input = Some(session);
                    println!("input: session open");
                }
                Err(e) => println!("input: {e}"),
            },
            "key" => {
                let (Some(chord), Some(session), Some(wanted)) = (rest.first(), &input, &expectation) else {
                    println!("key: refused, it needs `input` and `expect` first");
                    continue;
                };
                let hold = Duration::from_millis(rest.get(1).and_then(|v| v.parse().ok()).unwrap_or(60));
                let keys = match keysyms(chord) {
                    Ok(keys) => keys,
                    Err(e) => {
                        println!("key: {e}");
                        continue;
                    }
                };
                let refusal = {
                    let mut w = world.0.lock().unwrap();
                    let focused: Vec<&Seen> = w.windows.values().filter(|s| s.active).collect();
                    let refusal = if !gate_open {
                        Some("no `idle` wait has passed".to_string())
                    } else if w.touched_by_someone {
                        Some("someone touched the session".to_string())
                    } else if focused.len() != 1 || !matches(focused[0], wanted, &marked) {
                        Some("the focused window is not the expected one".to_string())
                    } else {
                        None
                    };
                    if refusal.is_none() {
                        w.own_input_until = Some(Instant::now() + hold + OWN_INPUT);
                    }
                    refusal
                };
                if let Some(why) = refusal {
                    gate_open = false;
                    println!("key: refused {chord}: {why}");
                    continue;
                }
                let down: Vec<(u32, bool)> = keys.iter().map(|k| (*k, true)).collect();
                let up: Vec<(u32, bool)> = keys.iter().rev().map(|k| (*k, false)).collect();
                let sent = session.send_keysyms(&down);
                std::thread::sleep(hold);
                let released = session.send_keysyms(&up);
                std::thread::sleep(Duration::from_millis(150));
                println!(
                    "key: {chord} {}",
                    if sent && released { "sent" } else { "FAILED" }
                );
            }
            other => println!("unknown command {other:?}"),
        }
    }
    0
}

/// `cadent x11-shot <window name> <out.ppm>`: a picture of one X window of
/// that name, asked of the X server for that window alone, and what the
/// server says about it. How the pill is looked at on a display nobody is
/// looking at; it reads no other window.
pub fn x11_shot(name: &str, out: &str) -> i32 {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, MapState};
    let Ok((conn, number)) = x11rb::connect(None) else {
        eprintln!("x11-shot: no X server");
        return 1;
    };
    let root = conn.setup().roots[number].root;
    let Some(tree) = conn.query_tree(root).ok().and_then(|c| c.reply().ok()) else {
        return 1;
    };
    let named = |window: u32| {
        conn.get_property(false, window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|p| p.value == name.as_bytes())
    };
    let Some(window) = tree.children.iter().copied().find(|w| named(*w)) else {
        println!("x11-shot: no window named {name:?}");
        return 2;
    };
    let (Some(geometry), Some(attributes)) = (
        conn.get_geometry(window).ok().and_then(|c| c.reply().ok()),
        conn.get_window_attributes(window)
            .ok()
            .and_then(|c| c.reply().ok()),
    ) else {
        return 1;
    };
    let opacity = conn
        .intern_atom(false, b"_NET_WM_WINDOW_OPACITY")
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|atom| {
            conn.get_property(false, window, atom.atom, AtomEnum::CARDINAL, 0, 1)
                .ok()
        })
        .and_then(|c| c.reply().ok())
        .and_then(|p| p.value32().and_then(|mut v| v.next()));
    let mapped = attributes.map_state == MapState::VIEWABLE;
    println!(
        "x11-shot: {}x{} at {},{} depth {} override-redirect {} mapped {mapped} opacity {:?}",
        geometry.width,
        geometry.height,
        geometry.x,
        geometry.y,
        geometry.depth,
        attributes.override_redirect,
        opacity
    );
    if !mapped {
        return 0;
    }
    let Some(image) = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            window,
            0,
            0,
            geometry.width,
            geometry.height,
            !0,
        )
        .ok()
        .and_then(|c| c.reply().ok())
    else {
        println!("x11-shot: the server gave no picture");
        return 3;
    };
    let mut ppm = format!("P6\n{} {}\n255\n", geometry.width, geometry.height).into_bytes();
    for pixel in image.data.chunks_exact(4) {
        ppm.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
    }
    match std::fs::write(out, ppm) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("x11-shot: {e}");
            1
        }
    }
}
