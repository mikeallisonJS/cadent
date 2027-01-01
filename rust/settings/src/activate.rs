//! Bringing a window to the front on Wayland with somebody else's leave.
//!
//! A Wayland compositor gives the keyboard only to a window that shows an
//! activation token, and gives tokens to whoever the user is working in. A
//! second launch of Cadent is started by a launcher that holds such a token
//! and passes it on in `XDG_ACTIVATION_TOKEN`. The resident process hands
//! it here, and this spends it on the window (`xdg_activation_v1.activate`).
//! Without one a window can only ask, and KWin marks it as wanting attention.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

struct Nothing;

impl Dispatch<WlRegistry, GlobalListContents> for Nothing {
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

impl Dispatch<XdgActivationV1, ()> for Nothing {
    fn event(
        _: &mut Self,
        _: &XdgActivationV1,
        _: <XdgActivationV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Spend `token` on this window. False where the window is not a Wayland
/// surface or the compositor has no activation protocol; the caller then
/// asks the ordinary way.
pub fn with_token(window: &(impl HasDisplayHandle + HasWindowHandle), token: &str) -> bool {
    let (Ok(display), Ok(surface)) = (window.display_handle(), window.window_handle()) else {
        return false;
    };
    let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
        (display.as_raw(), surface.as_raw())
    else {
        return false;
    };
    // SAFETY: both pointers are the toolkit's own live libwayland objects,
    // and this runs on the thread that owns the window.
    let conn =
        Connection::from_backend(unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) });
    let Ok((globals, events)) = registry_queue_init::<Nothing>(&conn) else {
        return false;
    };
    let Ok(activation) = globals.bind::<XdgActivationV1, _, _>(&events.handle(), 1..=1, ()) else {
        return false;
    };
    let Ok(id) = (unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast()) })
    else {
        return false;
    };
    let Ok(surface) = WlSurface::from_id(&conn, id) else {
        return false;
    };
    activation.activate(token.to_string(), &surface);
    activation.destroy();
    conn.flush().is_ok()
}
