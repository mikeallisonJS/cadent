//! The focused window's app id on Plasma, from KWin's
//! `org_kde_plasma_window_management` (ADR 0009).
//!
//! Wayland gives a background client no portal for "which window is focused",
//! so Plasma is asked over the compositor's own protocol. KWin offers it only
//! to a client whose desktop file declares
//! `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management`, and finds
//! that file by the client's executable. Where it is not offered there is no
//! per-app identity, and `connect` answers `None`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::{
    self, OrgKdePlasmaWindow,
};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::{
    self, OrgKdePlasmaWindowManagement,
};

/// The newest version this speaks: windows announced by uuid (since 13), and
/// nothing of the stacking-order object that 17 adds.
const NEWEST_VERSION: u32 = 16;
const FIRST_VERSION_WITH_UUIDS: u32 = 13;
const STATE_ACTIVE: u32 = 1;

#[derive(Default)]
struct Seen {
    app_id: String,
    active: bool,
}

type Windows = Arc<Mutex<HashMap<ObjectId, Seen>>>;

struct State {
    windows: Windows,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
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
        let window = match event {
            org_kde_plasma_window_management::Event::WindowWithUuid { uuid, .. } => {
                manager.get_window_by_uuid(uuid, queue, ())
            }
            org_kde_plasma_window_management::Event::Window { id }
                if manager.version() < FIRST_VERSION_WITH_UUIDS =>
            {
                manager.get_window(id, queue, ())
            }
            _ => return,
        };
        state.windows.lock().unwrap().insert(window.id(), Seen::default());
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
        let mut windows = state.windows.lock().unwrap();
        match event {
            org_kde_plasma_window::Event::AppIdChanged { app_id } => {
                if let Some(seen) = windows.get_mut(&window.id()) {
                    seen.app_id = app_id;
                }
            }
            org_kde_plasma_window::Event::StateChanged { flags } => {
                if let Some(seen) = windows.get_mut(&window.id()) {
                    seen.active = flags & STATE_ACTIVE != 0;
                }
            }
            org_kde_plasma_window::Event::Unmapped => {
                windows.remove(&window.id());
                window.destroy();
            }
            _ => {}
        }
    }
}

pub struct PlasmaWindows {
    windows: Windows,
}

impl PlasmaWindows {
    /// A live tracker, or `None` where the compositor does not offer the
    /// protocol to this client.
    pub fn connect() -> Option<PlasmaWindows> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, mut events) = registry_queue_init::<State>(&conn).ok()?;
        let queue = events.handle();
        let _manager: OrgKdePlasmaWindowManagement = globals.bind(&queue, 1..=NEWEST_VERSION, ()).ok()?;
        let windows = Windows::default();
        let mut state = State {
            windows: windows.clone(),
        };
        events.roundtrip(&mut state).ok()?;
        events.roundtrip(&mut state).ok()?;
        std::thread::Builder::new()
            .name("cadent-plasma-windows".into())
            .spawn(move || {
                let _keep = _manager;
                while events.blocking_dispatch(&mut state).is_ok() {}
                crate::info!("wayland connection ended; the focused app is now unknown");
            })
            .ok()?;
        Some(PlasmaWindows { windows })
    }

    pub fn focused_app_id(&self) -> Option<String> {
        self.windows
            .lock()
            .unwrap()
            .values()
            .find(|seen| seen.active && !seen.app_id.is_empty())
            .map(|seen| seen.app_id.clone())
    }
}
