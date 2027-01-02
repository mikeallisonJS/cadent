//! What the desktop says about looks, and its file dialog, for Cadent's
//! windows on Linux: `desktop.py`, ported.
//!
//! Every answer is a field of one `ReadAll` of the Settings portal, taken
//! when the connection is made and kept fresh by `SettingChanged`. With no
//! portal the snapshot stays empty and every answer is the plain one, which
//! is not a fault. The file dialog is the FileChooser portal, so it is the
//! desktop's own on KDE and on GNOME alike.

use super::portal::{Options, Portal, Results, SETTINGS};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use zbus::{OwnedVariant, Variant};

pub const APPEARANCE: &str = "org.freedesktop.appearance";
pub const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
pub const GNOME_A11Y: &str = "org.gnome.desktop.a11y.interface";
pub const KDE_GLOBALS: &str = "org.kde.kdeglobals.KDE";
pub const KDE_WINDOW_COLORS: &str = "org.kde.kdeglobals.Colors:Window";
pub const KDE_SELECTION_COLORS: &str = "org.kde.kdeglobals.Colors:Selection";
pub const KDE_BUTTON_COLORS: &str = "org.kde.kdeglobals.Colors:Button";
const NAMESPACES: [&str; 7] = [
    APPEARANCE,
    GNOME_INTERFACE,
    GNOME_A11Y,
    KDE_GLOBALS,
    KDE_WINDOW_COLORS,
    KDE_SELECTION_COLORS,
    KDE_BUTTON_COLORS,
];
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const COLOR_SCHEME_DARK: f64 = 1.0;
const COLOR_SCHEME_LIGHT: f64 = 2.0;
const MORE_CONTRAST: f64 = 1.0;
const REDUCED_MOTION: f64 = 1.0;
const GLOB: u32 = 0;
const CHOSEN: u32 = 0;

/// A setting as the portal sends it, less the wrapping.
#[derive(Debug, Clone, PartialEq)]
pub enum Plain {
    Number(f64),
    Flag(bool),
    Text(String),
}

fn plain(value: &Variant) -> Option<Plain> {
    Some(match value {
        Variant::Variant(inner) => return plain(inner),
        Variant::U8(n) => Plain::Number(*n as f64),
        Variant::I16(n) => Plain::Number(*n as f64),
        Variant::U16(n) => Plain::Number(*n as f64),
        Variant::I32(n) => Plain::Number(*n as f64),
        Variant::U32(n) => Plain::Number(*n as f64),
        Variant::I64(n) => Plain::Number(*n as f64),
        Variant::U64(n) => Plain::Number(*n as f64),
        Variant::F64(n) => Plain::Number(*n),
        Variant::Bool(flag) => Plain::Flag(*flag),
        Variant::Str(text) => Plain::Text(text.to_string()),
        _ => return None,
    })
}

/// The settings read so far, by namespace and key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot(HashMap<(String, String), Plain>);

impl Snapshot {
    pub fn set(&mut self, namespace: &str, key: &str, value: Plain) {
        self.0.insert((namespace.to_string(), key.to_string()), value);
    }

    fn get(&self, namespace: &str, key: &str) -> Option<&Plain> {
        self.0.get(&(namespace.to_string(), key.to_string()))
    }

    /// A number, whether the desktop sent one or, as KDE does for its own
    /// file's values, wrote it out as text.
    fn number(&self, namespace: &str, key: &str) -> Option<f64> {
        match self.get(namespace, key)? {
            Plain::Number(n) => Some(*n),
            Plain::Text(text) => text.trim().parse().ok(),
            Plain::Flag(_) => None,
        }
    }

    fn flag(&self, namespace: &str, key: &str) -> Option<bool> {
        match self.get(namespace, key)? {
            Plain::Flag(flag) => Some(*flag),
            Plain::Number(n) => Some(*n != 0.0),
            Plain::Text(text) => match text.trim() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
        }
    }

    /// Whether apps are asked to be light. `None` where the desktop has no
    /// preference or says nothing.
    pub fn light(&self) -> Option<bool> {
        match self.number(APPEARANCE, "color-scheme") {
            Some(scheme) if scheme == COLOR_SCHEME_LIGHT => Some(true),
            Some(scheme) if scheme == COLOR_SCHEME_DARK => Some(false),
            _ => None,
        }
    }

    pub fn high_contrast(&self) -> bool {
        match self.number(APPEARANCE, "contrast") {
            Some(contrast) => contrast == MORE_CONTRAST,
            None => self.flag(GNOME_A11Y, "high-contrast") == Some(true),
        }
    }

    /// GNOME's text size. No other desktop publishes one: Plasma scales the
    /// display, which reaches a window as its scale factor.
    pub fn text_scale(&self) -> f64 {
        self.number(GNOME_INTERFACE, "text-scaling-factor")
            .filter(|scale| *scale > 0.0)
            .unwrap_or(1.0)
    }

    pub fn animations(&self) -> bool {
        if let Some(reduced) = self.number(APPEARANCE, "reduced-motion") {
            return reduced != REDUCED_MOTION;
        }
        if let Some(enabled) = self.flag(GNOME_INTERFACE, "enable-animations") {
            return enabled;
        }
        self.number(KDE_GLOBALS, "AnimationDurationFactor") != Some(0.0)
    }

    /// One of Plasma's own colours as `0xRRGGBB`: `kdeglobals` writes
    /// `BackgroundNormal=252,252,252`, or `#fcfcfc`.
    pub fn kde_color(&self, namespace: &str, key: &str) -> Option<u32> {
        let Plain::Text(text) = self.get(namespace, key)? else {
            return None;
        };
        if let Some(hex) = text.trim().strip_prefix('#') {
            return u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
        }
        let parts: Vec<u32> = text
            .split(',')
            .map(|part| part.trim().parse::<u32>().ok().filter(|part| *part <= 255))
            .collect::<Option<_>>()?;
        match parts[..] {
            [red, green, blue] | [red, green, blue, _] => Some(red << 16 | green << 8 | blue),
            _ => None,
        }
    }
}

/// A path as the portal gives it back: `file:///a%20b` is `/a b`.
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut raw = path.bytes();
    while let Some(byte) = raw.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let pair = [raw.next()?, raw.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?);
    }
    Some(PathBuf::from(std::ffi::OsString::from(
        String::from_utf8(bytes).ok()?,
    )))
}

pub struct DesktopSettings {
    portal: Arc<Portal>,
    values: Arc<Mutex<Snapshot>>,
}

impl DesktopSettings {
    /// A connection, a subscription and one read. `Err` only where there is
    /// no session bus to ask; a bus with no portal on it gives an empty
    /// snapshot.
    pub fn connect() -> Result<DesktopSettings, String> {
        DesktopSettings::connect_telling(|_| {})
    }

    /// The same, and `on_change` is told what the settings are each time the
    /// desktop changes one, on the connection's own thread.
    pub fn connect_telling(
        on_change: impl Fn(&Snapshot) + Send + Sync + 'static,
    ) -> Result<DesktopSettings, String> {
        let portal = Portal::connect()?;
        let values = Arc::new(Mutex::new(Snapshot::default()));
        let changed = values.clone();
        portal.on_signal(Box::new(move |interface, member, _, message| {
            if interface != SETTINGS || member != "SettingChanged" {
                return;
            }
            if let Ok((namespace, key, value)) =
                message.body().deserialize::<(String, String, OwnedVariant)>()
            {
                if let Some(value) = plain(&value) {
                    let now = {
                        let mut values = changed.lock().unwrap();
                        values.set(&namespace, &key, value);
                        values.clone()
                    };
                    on_change(&now);
                }
            }
        }));
        match portal.call(SETTINGS, "ReadAll", &(NAMESPACES.to_vec(),)) {
            Ok(reply) => {
                let read = reply
                    .body()
                    .deserialize::<HashMap<String, HashMap<String, OwnedVariant>>>()
                    .unwrap_or_default();
                let mut values = values.lock().unwrap();
                for (namespace, entries) in &read {
                    for (key, value) in entries {
                        if let Some(value) = plain(value) {
                            values.set(namespace, key, value);
                        }
                    }
                }
            }
            Err(e) => crate::info!("no settings snapshot, using plain answers: {e}"),
        }
        Ok(DesktopSettings { portal, values })
    }

    pub fn snapshot(&self) -> Snapshot {
        self.values.lock().unwrap().clone()
    }

    /// Whether the desktop wants animations, as it stands now.
    pub fn animations(&self) -> bool {
        self.values.lock().unwrap().animations()
    }

    /// Ask for one file whose name matches `pattern`, in the desktop's own
    /// dialog, over the window `parent` names (`x11:<id in hex>`, or empty
    /// for none). Returns at once: `on_chosen` runs on a thread of its own if,
    /// and when, a file is chosen, and never if the user backs out.
    pub fn choose_file(
        &self,
        parent: &str,
        title: &str,
        filter_name: &str,
        pattern: &str,
        start: &Path,
        on_chosen: impl FnOnce(PathBuf) + Send + 'static,
    ) -> Result<(), String> {
        let folder = [Some(start), start.parent()]
            .into_iter()
            .flatten()
            .find(|folder| folder.is_dir())
            .map(|folder| {
                let mut bytes = folder.as_os_str().as_encoded_bytes().to_vec();
                bytes.push(0);
                bytes
            });
        let filters = vec![
            (filter_name.to_string(), vec![(GLOB, pattern.to_string())]),
            ("All files".to_string(), vec![(GLOB, "*".to_string())]),
        ];
        self.portal.consent_request(
            FILE_CHOOSER,
            "OpenFile",
            |token| {
                let mut options: Options = HashMap::new();
                options.insert("handle_token", Variant::from(token.to_string()));
                options.insert("modal", Variant::from(true));
                options.insert("filters", Variant::from(filters));
                if let Some(folder) = folder {
                    options.insert("current_folder", Variant::from(folder));
                }
                (parent, title, options)
            },
            move |code, results: Results| {
                let chosen = results
                    .get("uris")
                    .and_then(|uris| uris.try_clone().ok())
                    .and_then(|uris| Vec::<String>::try_from(uris).ok())
                    .and_then(|uris| uris.first().and_then(|uri| path_of_uri(uri)));
                if let (CHOSEN, Some(file)) = (code, chosen) {
                    on_chosen(file);
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(entries: &[(&str, &str, Plain)]) -> Snapshot {
        let mut snapshot = Snapshot::default();
        for (namespace, key, value) in entries {
            snapshot.set(namespace, key, value.clone());
        }
        snapshot
    }

    #[test]
    fn an_empty_snapshot_gives_the_plain_answers() {
        let nothing = Snapshot::default();
        assert_eq!(nothing.light(), None);
        assert!(!nothing.high_contrast());
        assert_eq!(nothing.text_scale(), 1.0);
        assert!(nothing.animations());
    }

    #[test]
    fn the_colour_scheme_is_light_dark_or_no_preference() {
        let scheme = |value: f64| snapshot(&[(APPEARANCE, "color-scheme", Plain::Number(value))]).light();
        assert_eq!(scheme(0.0), None);
        assert_eq!(scheme(1.0), Some(false));
        assert_eq!(scheme(2.0), Some(true));
        assert_eq!(scheme(7.0), None);
    }

    #[test]
    fn contrast_is_the_portals_answer_before_gnomes_own() {
        let both = snapshot(&[
            (APPEARANCE, "contrast", Plain::Number(0.0)),
            (GNOME_A11Y, "high-contrast", Plain::Flag(true)),
        ]);
        assert!(!both.high_contrast());
        assert!(snapshot(&[(APPEARANCE, "contrast", Plain::Number(1.0))]).high_contrast());
        assert!(snapshot(&[(GNOME_A11Y, "high-contrast", Plain::Flag(true))]).high_contrast());
        assert!(!snapshot(&[(GNOME_A11Y, "high-contrast", Plain::Flag(false))]).high_contrast());
    }

    #[test]
    fn the_text_size_is_gnomes_and_never_nonsense() {
        let scale = |value: Plain| snapshot(&[(GNOME_INTERFACE, "text-scaling-factor", value)]).text_scale();
        assert_eq!(scale(Plain::Number(1.25)), 1.25);
        assert_eq!(scale(Plain::Number(0.0)), 1.0);
        assert_eq!(scale(Plain::Flag(true)), 1.0);
    }

    #[test]
    fn animations_follow_the_portal_then_gnome_then_plasmas_speed() {
        let reduced = snapshot(&[
            (APPEARANCE, "reduced-motion", Plain::Number(1.0)),
            (GNOME_INTERFACE, "enable-animations", Plain::Flag(true)),
        ]);
        assert!(!reduced.animations());
        let allowed = snapshot(&[
            (APPEARANCE, "reduced-motion", Plain::Number(0.0)),
            (KDE_GLOBALS, "AnimationDurationFactor", Plain::Text("0".into())),
        ]);
        assert!(allowed.animations());
        assert!(!snapshot(&[(GNOME_INTERFACE, "enable-animations", Plain::Flag(false))]).animations());
        let plasma =
            |factor: Plain| snapshot(&[(KDE_GLOBALS, "AnimationDurationFactor", factor)]).animations();
        assert!(!plasma(Plain::Text("0".into())));
        assert!(!plasma(Plain::Number(0.0)));
        assert!(plasma(Plain::Text("0.5".into())));
        assert!(plasma(Plain::Text("fast".into())));
    }

    #[test]
    fn plasmas_colours_are_read_from_either_spelling() {
        let color = |text: &str| {
            snapshot(&[(KDE_WINDOW_COLORS, "BackgroundNormal", Plain::Text(text.into()))])
                .kde_color(KDE_WINDOW_COLORS, "BackgroundNormal")
        };
        assert_eq!(color("252,252,252"), Some(0xFCFCFC));
        assert_eq!(color("35, 38, 41"), Some(0x232629));
        assert_eq!(color("61,174,233,128"), Some(0x3DAEE9));
        assert_eq!(color("#1b1e20"), Some(0x1B1E20));
        assert_eq!(color("300,0,0"), None);
        assert_eq!(color("red"), None);
        assert_eq!(color("1,2"), None);
    }

    #[test]
    fn a_file_uri_is_a_path_with_its_escapes_undone() {
        assert_eq!(
            path_of_uri("file:///home/me/models/a%20model.gguf"),
            Some(PathBuf::from("/home/me/models/a model.gguf"))
        );
        assert_eq!(
            path_of_uri("file://localhost/tmp/m%C3%A9.gguf"),
            Some(PathBuf::from("/tmp/mé.gguf"))
        );
        assert_eq!(path_of_uri("https://example.com/a.gguf"), None);
        assert_eq!(path_of_uri("file:///bad%2"), None);
    }
}
