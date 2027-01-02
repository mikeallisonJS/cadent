//! The clipboard through `ext-data-control-v1` (ADR 0007).
//!
//! KWin and the wlroots compositors let a background client own and read the
//! selection without focus. `zwlr_data_control_v1` is the same protocol under
//! an older name and is used where only that is offered.
//!
//! `sequence_number()` counts selection events. A write ends in a roundtrip,
//! so the event it provokes has been counted before the caller reads the
//! counter, and only someone else's later write moves it again.

use super::Clipboard;
use std::io::{Read, Write};
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::time::Duration;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, QueueHandle};

pub const TEXT_MIMES: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
pub const HIDE_FROM_HISTORY: &str = "x-kde-passwordManagerHint";
pub const HIDE_VALUE: &[u8] = b"secret";
const READ_TIMEOUT: Duration = Duration::from_secs(1);
const SYNC_TIMEOUT: Duration = Duration::from_secs(2);

const EXT_MANAGER: &str = "ext_data_control_manager_v1";
const WLR_MANAGER: &str = "zwlr_data_control_manager_v1";
const VIRTUAL_KEYBOARD: &str = "zwp_virtual_keyboard_manager_v1";

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

fn read_with_timeout(fd: OwnedFd) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("cadent-clipboard-read".into())
        .spawn(move || {
            let mut data = Vec::new();
            let _ = tx.send(std::fs::File::from(fd).read_to_end(&mut data).ok().map(|_| data));
        });
    rx.recv_timeout(READ_TIMEOUT).ok().flatten()
}

fn write_in_background(fd: OwnedFd, data: Vec<u8>) {
    let _ = std::thread::Builder::new()
        .name("cadent-clipboard-write".into())
        .spawn(move || {
            let _ = std::fs::File::from(fd).write_all(&data);
        });
}

struct ProbeState;

impl Dispatch<WlRegistry, GlobalListContents> for ProbeState {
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

/// What the compositor lists, read once at start.
#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub data_control: bool,
    pub ext: bool,
    pub virtual_keyboard: bool,
}

pub fn probe() -> Probe {
    let Ok(conn) = Connection::connect_to_env() else {
        return Probe::default();
    };
    let Ok((globals, _queue)) = registry_queue_init::<ProbeState>(&conn) else {
        return Probe::default();
    };
    globals.contents().with_list(|list| {
        let has = |name: &str| list.iter().any(|g| g.interface == name);
        Probe {
            data_control: (has(EXT_MANAGER) || has(WLR_MANAGER)) && has("wl_seat"),
            ext: has(EXT_MANAGER),
            virtual_keyboard: has(VIRTUAL_KEYBOARD),
        }
    })
}

trait Backend: Send + Sync {
    fn get_text(&self) -> Option<String>;
    fn set_text(&self, text: &str, hide: bool) -> Result<(), String>;
    fn sequence_number(&self) -> u64;
}

macro_rules! flavour {
    ($module:ident, $protocol:path,
     $manager_mod:ident :: $Manager:ident, $device_mod:ident :: $Device:ident,
     $source_mod:ident :: $Source:ident, $offer_mod:ident :: $Offer:ident) => {
        mod $module {
            use super::*;
            use std::collections::HashMap;
            use std::sync::atomic::{AtomicU64, Ordering};
            use std::sync::{Arc, Condvar, Mutex};
            use wayland_client::backend::ObjectId;
            use wayland_client::protocol::wl_callback::{self, WlCallback};
            use wayland_client::protocol::wl_seat::WlSeat;
            use wayland_client::{event_created_child, Proxy};
            use $protocol::{
                $device_mod::{self, $Device}, $manager_mod::$Manager, $offer_mod::{self, $Offer},
                $source_mod::{self, $Source},
            };

            #[derive(Default)]
            struct Inner {
                seq: u64,
                own: Option<($Source, String)>,
                offer: Option<$Offer>,
                mimes: HashMap<ObjectId, Vec<String>>,
                synced: u64,
            }

            type Shared = Arc<(Mutex<Inner>, Condvar)>;

            struct State {
                shared: Shared,
            }

            impl Dispatch<WlRegistry, GlobalListContents> for State {
                fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event,
                         _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<WlSeat, ()> for State {
                fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(),
                         _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<$Manager, ()> for State {
                fn event(_: &mut Self, _: &$Manager, _: <$Manager as Proxy>::Event, _: &(),
                         _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<WlCallback, u64> for State {
                fn event(state: &mut Self, _: &WlCallback, event: wl_callback::Event, serial: &u64,
                         _: &Connection, _: &QueueHandle<Self>) {
                    if let wl_callback::Event::Done { .. } = event {
                        let (lock, changed) = &*state.shared;
                        let mut inner = lock.lock().unwrap();
                        inner.synced = inner.synced.max(*serial);
                        changed.notify_all();
                    }
                }
            }

            impl Dispatch<$Device, ()> for State {
                fn event(state: &mut Self, _: &$Device, event: $device_mod::Event, _: &(),
                         _: &Connection, _: &QueueHandle<Self>) {
                    let mut inner = state.shared.0.lock().unwrap();
                    match event {
                        $device_mod::Event::DataOffer { id } => {
                            inner.mimes.insert(id.id(), Vec::new());
                        }
                        $device_mod::Event::Selection { id } => {
                            inner.seq += 1;
                            let old = std::mem::replace(&mut inner.offer, id);
                            if let Some(old) = old {
                                if inner.offer.as_ref() != Some(&old) {
                                    inner.mimes.remove(&old.id());
                                    old.destroy();
                                }
                            }
                        }
                        $device_mod::Event::PrimarySelection { id: Some(offer) } => {
                            inner.mimes.remove(&offer.id());
                            offer.destroy();
                        }
                        _ => {}
                    }
                }

                event_created_child!(State, $Device, [
                    $device_mod::EVT_DATA_OFFER_OPCODE => ($Offer, ()),
                ]);
            }

            impl Dispatch<$Offer, ()> for State {
                fn event(state: &mut Self, offer: &$Offer, event: $offer_mod::Event, _: &(),
                         _: &Connection, _: &QueueHandle<Self>) {
                    if let $offer_mod::Event::Offer { mime_type } = event {
                        let mut inner = state.shared.0.lock().unwrap();
                        if let Some(mimes) = inner.mimes.get_mut(&offer.id()) {
                            mimes.push(mime_type);
                        }
                    }
                }
            }

            impl Dispatch<$Source, ()> for State {
                fn event(state: &mut Self, source: &$Source, event: $source_mod::Event, _: &(),
                         _: &Connection, _: &QueueHandle<Self>) {
                    let mut inner = state.shared.0.lock().unwrap();
                    let ours = inner.own.as_ref().map(|(own, _)| own == source).unwrap_or(false);
                    match event {
                        $source_mod::Event::Send { mime_type, fd } if ours => {
                            let data = if mime_type == HIDE_FROM_HISTORY {
                                HIDE_VALUE.to_vec()
                            } else {
                                inner.own.as_ref().map(|(_, text)| text.clone().into_bytes()).unwrap_or_default()
                            };
                            write_in_background(fd, data);
                        }
                        $source_mod::Event::Cancelled if ours => {
                            inner.own = None;
                            source.destroy();
                        }
                        _ => {}
                    }
                }
            }

            pub struct Client {
                conn: Connection,
                queue: QueueHandle<State>,
                manager: $Manager,
                device: $Device,
                shared: Shared,
                syncs: AtomicU64,
            }

            impl Client {
                pub fn connect() -> Result<Client, String> {
                    let conn = Connection::connect_to_env().map_err(err)?;
                    let (globals, mut events) = registry_queue_init::<State>(&conn).map_err(err)?;
                    let queue = events.handle();
                    let manager: $Manager = globals.bind(&queue, 1..=1, ()).map_err(err)?;
                    let seat: WlSeat = globals.bind(&queue, 1..=1, ()).map_err(err)?;
                    let device = manager.get_data_device(&seat, &queue, ());
                    let shared: Shared = Arc::default();
                    let mut state = State { shared: shared.clone() };
                    events.roundtrip(&mut state).map_err(err)?;
                    std::thread::Builder::new()
                        .name("cadent-wayland".into())
                        .spawn(move || {
                            while events.blocking_dispatch(&mut state).is_ok() {}
                            crate::warn!("wayland connection ended; the clipboard is gone");
                        })
                        .map_err(err)?;
                    Ok(Client { conn, queue, manager, device, shared, syncs: AtomicU64::new(0) })
                }

                fn roundtrip(&self) -> bool {
                    let serial = self.syncs.fetch_add(1, Ordering::Relaxed) + 1;
                    self.conn.display().sync(&self.queue, serial);
                    if self.conn.flush().is_err() {
                        return false;
                    }
                    let (lock, changed) = &*self.shared;
                    let inner = lock.lock().unwrap();
                    let (_inner, timeout) = changed
                        .wait_timeout_while(inner, SYNC_TIMEOUT, |i| i.synced < serial)
                        .unwrap();
                    !timeout.timed_out()
                }
            }

            impl Backend for Client {
                fn get_text(&self) -> Option<String> {
                    let (offer, mime) = {
                        let inner = self.shared.0.lock().unwrap();
                        if let Some((_, text)) = &inner.own {
                            return Some(text.clone());
                        }
                        let offer = inner.offer.clone()?;
                        let mimes = inner.mimes.get(&offer.id())?;
                        let mime = TEXT_MIMES.iter().find(|m| mimes.iter().any(|have| have == *m))?;
                        (offer, mime.to_string())
                    };
                    let (read, write) = pipe().ok()?;
                    offer.receive(mime, write.as_fd());
                    self.conn.flush().ok()?;
                    drop(write);
                    read_with_timeout(read).map(|data| String::from_utf8_lossy(&data).into_owned())
                }

                fn set_text(&self, text: &str, hide: bool) -> Result<(), String> {
                    let source = self.manager.create_data_source(&self.queue, ());
                    for mime in TEXT_MIMES {
                        source.offer(mime.to_string());
                    }
                    if hide {
                        source.offer(HIDE_FROM_HISTORY.to_string());
                    }
                    let previous = {
                        let mut inner = self.shared.0.lock().unwrap();
                        inner.own.replace((source.clone(), text.to_string()))
                    };
                    self.device.set_selection(Some(&source));
                    if let Some((previous, _)) = previous {
                        previous.destroy();
                    }
                    if self.roundtrip() {
                        Ok(())
                    } else {
                        Err("the compositor did not take the selection".into())
                    }
                }

                fn sequence_number(&self) -> u64 {
                    self.shared.0.lock().unwrap().seq
                }
            }
        }
    };
}

flavour!(
    ext,
    wayland_protocols::ext::data_control::v1::client,
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_device_v1::ExtDataControlDeviceV1,
    ext_data_control_source_v1::ExtDataControlSourceV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1
);

flavour!(
    wlr,
    wayland_protocols_wlr::data_control::v1::client,
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    zwlr_data_control_source_v1::ZwlrDataControlSourceV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1
);

pub struct DataControlClipboard {
    backend: Box<dyn Backend>,
}

impl DataControlClipboard {
    pub fn connect() -> Result<Self, String> {
        let backend: Box<dyn Backend> = if probe().ext {
            Box::new(ext::Client::connect()?)
        } else {
            Box::new(wlr::Client::connect()?)
        };
        Ok(DataControlClipboard { backend })
    }
}

impl Clipboard for DataControlClipboard {
    fn get_text(&self) -> Option<String> {
        self.backend.get_text()
    }

    fn set_text(&self, text: &str, exclude_from_history: bool) -> Result<(), String> {
        self.backend.set_text(text, exclude_from_history)
    }

    fn sequence_number(&self) -> u64 {
        self.backend.sequence_number()
    }
}
