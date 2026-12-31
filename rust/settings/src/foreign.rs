//! A Wayland window's name for another process.
//!
//! A portal keeps its dialog over the window that asked when it is told
//! which window that is. An X window has an id. A Wayland surface has no
//! name outside its own connection until it is exported through
//! `xdg-foreign`, which answers with a handle the portal takes as
//! `wayland:<handle>`. The toolkit owns the connection; this speaks on it
//! through a queue of its own, which is what the Wayland library has for a
//! display somebody else opened.

use std::ffi::c_void;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::xdg::foreign::zv2::client::zxdg_exported_v2::{self, ZxdgExportedV2};
use wayland_protocols::xdg::foreign::zv2::client::zxdg_exporter_v2::ZxdgExporterV2;

const EXPORTER: &str = "zxdg_exporter_v2";

#[derive(Default)]
struct Heard {
    exporter: Option<ZxdgExporterV2>,
    handle: Option<String>,
}

impl Dispatch<WlRegistry, ()> for Heard {
    fn event(
        heard: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, .. } = event {
            if interface == EXPORTER && heard.exporter.is_none() {
                heard.exporter = Some(registry.bind(name, 1, queue, ()));
            }
        }
    }
}

impl Dispatch<ZxdgExporterV2, ()> for Heard {
    fn event(
        _: &mut Self,
        _: &ZxdgExporterV2,
        _: <ZxdgExporterV2 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZxdgExportedV2, ()> for Heard {
    fn event(
        heard: &mut Self,
        _: &ZxdgExportedV2,
        event: zxdg_exported_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            heard.handle = Some(handle);
        }
    }
}

/// A window exported, for as long as this is kept.
pub struct Exported {
    handle: String,
    _export: ZxdgExportedV2,
    _queue: EventQueue<Heard>,
}

impl Exported {
    /// The window as a portal wants it named.
    pub fn parent(&self) -> String {
        format!("wayland:{}", self.handle)
    }
}

/// Export the toplevel `surface` of the connection `display`. `None` where
/// the compositor has no `xdg-foreign`, or does not answer.
///
/// # Safety
///
/// Both are the toolkit's own pointers, a `wl_display` and a `wl_surface`
/// that has its toplevel role, and both outlive what is returned.
pub unsafe fn export(display: *mut c_void, surface: *mut c_void) -> Option<Exported> {
    let connection = Connection::from_backend(Backend::from_foreign_display(display.cast()));
    let mut queue = connection.new_event_queue::<Heard>();
    let handle = queue.handle();
    let _registry = connection.display().get_registry(&handle, ());
    let mut heard = Heard::default();
    queue.roundtrip(&mut heard).ok()?;
    let exporter = heard.exporter.clone()?;
    let id = ObjectId::from_ptr(WlSurface::interface(), surface.cast()).ok()?;
    let surface = WlSurface::from_id(&connection, id).ok()?;
    let export = exporter.export_toplevel(&surface, &handle, ());
    queue.roundtrip(&mut heard).ok()?;
    Some(Exported {
        handle: heard.handle?,
        _export: export,
        _queue: queue,
    })
}
