//! The one D-Bus connection and the portal plumbing (ADR 0013).
//!
//! Two timeout classes, as in today's app. A **bounded** call or request
//! waits a few seconds, then the rung fails. A **consent** request raises a
//! dialog a human answers, so nothing waits on it: its outcome arrives on a
//! thread of its own.

use futures_util::StreamExt;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::{Connection, MatchRule, Message, MessageStream};
use zbus::{DynamicType, OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

pub const BOUNDED_TIMEOUT: Duration = Duration::from_secs(5);
pub const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
pub const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
pub const GLOBAL_SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
pub const REMOTE_DESKTOP: &str = "org.freedesktop.portal.RemoteDesktop";
pub const CLIPBOARD: &str = "org.freedesktop.portal.Clipboard";
pub const SETTINGS: &str = "org.freedesktop.portal.Settings";
pub const SESSION_IFACE: &str = "org.freedesktop.portal.Session";
pub const TODAYS_APP_ID: &str = "com.mikeallisonjs.cadent";
/// The desktop id Cadent answers to (ADR 0009): its launcher entry's name,
/// its windows' app id, and who the portal records a grant for. A packaged
/// preview is built with `CADENT_APP_ID` set, so that it sits beside an
/// installed Cadent with an entry, grants and shortcuts of its own.
pub const APP_ID: &str = match option_env!("CADENT_APP_ID") {
    Some(id) => id,
    None => TODAYS_APP_ID,
};
const COLOR_SCHEME_LIGHT: u32 = 2;

pub type Options<'a> = HashMap<&'a str, Value<'a>>;
pub type Results = HashMap<String, OwnedValue>;
pub type SignalHandler = Box<dyn Fn(&str, &str, &str, &Message) + Send + Sync>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// The id this process goes by: the build's, unless `CADENT_APP_ID` in the
/// environment names another, as a test driver's does.
pub fn app_id() -> String {
    std::env::var("CADENT_APP_ID").unwrap_or_else(|_| APP_ID.to_string())
}

pub struct Portal {
    conn: Connection,
    unique: String,
    counter: AtomicU32,
    pending: Mutex<HashMap<String, Sender<Message>>>,
    handlers: Mutex<Vec<SignalHandler>>,
}

impl Portal {
    pub fn connect() -> Result<Arc<Portal>, String> {
        let conn = zbus::block_on(async {
            zbus::connection::Builder::session()
                .method_timeout(BOUNDED_TIMEOUT)
                .build()
                .await
        })
        .map_err(|e| format!("no session bus: {e}"))?;
        let unique = conn
            .unique_name()
            .map(|n| n.to_string())
            .ok_or("the bus gave no name")?;
        let portal = Arc::new(Portal {
            conn,
            unique,
            counter: AtomicU32::new(1),
            pending: Mutex::default(),
            handlers: Mutex::default(),
        });
        portal.register_identity();
        let stream = zbus::block_on(async {
            let rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path_namespace(PORTAL_PATH)
                .build()?;
            MessageStream::for_match_rule(rule, &portal.conn, None).await
        })
        .map_err(err)?;
        let dispatcher = portal.clone();
        std::thread::Builder::new()
            .name("cadent-portal".into())
            .spawn(move || dispatcher.dispatch(stream))
            .map_err(err)?;
        Ok(portal)
    }

    /// Tell the portal which app this is, so the grants it records are
    /// Cadent's and not an anonymous client's (ADR 0009). Older portals have
    /// no registry; then the session's cgroup decides.
    fn register_identity(&self) {
        let app_id = app_id();
        if app_id.is_empty() {
            return;
        }
        let options: Options = HashMap::new();
        let outcome = zbus::block_on(self.conn.call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some("org.freedesktop.host.portal.Registry"),
            "Register",
            &(app_id.as_str(), options),
        ));
        match outcome {
            Ok(_) => crate::info!("portal: registered as {app_id}"),
            Err(e) => crate::info!("portal: no host registry ({e}); the desktop picks the app id"),
        }
    }

    fn dispatch(&self, mut stream: MessageStream) {
        zbus::block_on(async {
            while let Some(message) = stream.next().await {
                let Ok(message) = message else { continue };
                let header = message.header();
                let (Some(path), Some(interface), Some(member)) =
                    (header.path(), header.interface(), header.member())
                else {
                    continue;
                };
                let (path, interface, member) = (path.to_string(), interface.to_string(), member.to_string());
                drop(header);
                if interface == REQUEST_IFACE && member == "Response" {
                    if let Some(waiter) = self.pending.lock().unwrap().remove(&path) {
                        let _ = waiter.send(message);
                    }
                    continue;
                }
                for handler in self.handlers.lock().unwrap().iter() {
                    handler(&interface, &member, &path, &message);
                }
            }
        });
        crate::warn!("portal: the bus connection ended");
    }

    pub fn on_signal(&self, handler: SignalHandler) {
        self.handlers.lock().unwrap().push(handler);
    }

    pub fn new_token(&self) -> String {
        format!(
            "cadent_{}_{}",
            std::process::id(),
            self.counter.fetch_add(1, Ordering::Relaxed)
        )
    }

    fn sender_token(&self) -> String {
        self.unique.trim_start_matches(':').replace('.', "_")
    }

    /// A method call and its reply (bounded class).
    pub fn call<B>(&self, interface: &str, method: &str, body: &B) -> Result<Message, String>
    where
        B: serde::Serialize + DynamicType,
    {
        zbus::block_on(
            self.conn
                .call_method(Some(PORTAL_BUS), PORTAL_PATH, Some(interface), method, body),
        )
        .map_err(|e| format!("{interface}.{method}: {e}"))
    }

    fn start_request<B, F>(
        &self,
        interface: &str,
        method: &str,
        build: F,
    ) -> Result<std::sync::mpsc::Receiver<Message>, String>
    where
        B: serde::Serialize + DynamicType,
        F: FnOnce(&str) -> B,
    {
        let token = self.new_token();
        let expected = format!("{PORTAL_PATH}/request/{}/{token}", self.sender_token());
        let (tx, rx) = channel();
        self.pending.lock().unwrap().insert(expected.clone(), tx);
        let reply = self.call(interface, method, &build(&token));
        match reply {
            Ok(message) => {
                if let Ok(handle) = message.body().deserialize::<OwnedObjectPath>() {
                    if handle.as_str() != expected {
                        let mut pending = self.pending.lock().unwrap();
                        if let Some(tx) = pending.remove(&expected) {
                            pending.insert(handle.to_string(), tx);
                        }
                    }
                }
                Ok(rx)
            }
            Err(e) => {
                self.pending.lock().unwrap().remove(&expected);
                Err(e)
            }
        }
    }

    /// A portal Request awaited a bounded time: `(response code, results)`.
    pub fn bounded_request<B, F>(
        &self,
        interface: &str,
        method: &str,
        build: F,
    ) -> Result<(u32, Results), String>
    where
        B: serde::Serialize + DynamicType,
        F: FnOnce(&str) -> B,
    {
        let rx = self.start_request(interface, method, build)?;
        let message = rx
            .recv_timeout(BOUNDED_TIMEOUT)
            .map_err(|_| format!("{interface}.{method}: no Response in time"))?;
        message.body().deserialize::<(u32, Results)>().map_err(err)
    }

    /// A request a human answers. Never waited on by the caller: `on_response`
    /// runs on its own thread when, and if, the answer comes.
    pub fn consent_request<B, F, R>(
        &self,
        interface: &str,
        method: &str,
        build: F,
        on_response: R,
    ) -> Result<(), String>
    where
        B: serde::Serialize + DynamicType,
        F: FnOnce(&str) -> B,
        R: FnOnce(u32, Results) + Send + 'static,
    {
        let rx = self.start_request(interface, method, build)?;
        std::thread::Builder::new()
            .name("cadent-portal-consent".into())
            .spawn(move || {
                if let Ok(message) = rx.recv() {
                    if let Ok((code, results)) = message.body().deserialize::<(u32, Results)>() {
                        on_response(code, results);
                    }
                }
            })
            .map_err(err)?;
        Ok(())
    }

    /// Does the portal implement `interface`? An unreachable bus answers no.
    pub fn has_interface(&self, interface: &str) -> bool {
        let outcome = zbus::block_on(self.conn.call_method(
            Some(PORTAL_BUS),
            PORTAL_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(interface, "version"),
        ));
        if let Err(e) = &outcome {
            crate::info!("portal: {interface} unavailable: {e}");
        }
        outcome.is_ok()
    }

    pub fn color_scheme_is_light(&self) -> bool {
        let read = |method: &str| -> Option<u32> {
            let reply = self
                .call(SETTINGS, method, &("org.freedesktop.appearance", "color-scheme"))
                .ok()?;
            let value = reply.body().deserialize::<OwnedValue>().ok()?;
            let mut inner: Value = value.into();
            while let Value::Variant(boxed) = inner {
                inner = *boxed;
            }
            u32::try_from(inner).ok()
        };
        read("ReadOne").or_else(|| read("Read")) == Some(COLOR_SCHEME_LIGHT)
    }
}

pub fn text(results: &Results, key: &str) -> Option<String> {
    let value = results.get(key)?.try_clone().ok()?;
    String::try_from(value).ok().filter(|s| !s.is_empty())
}
