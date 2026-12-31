//! Installed apps and app identity from freedesktop `.desktop` files
//! (ADR 0009): `desktop_files.py`, ported.
//!
//! Plain XDG lookup with no X and no bus, so it is the same on every tier.
//! The identity Cadent stores for an app is its desktop-file id, so a rule
//! written under X11 still matches after a move to Wayland.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const FLATPAK_EXPORTS: [&str; 2] = [
    "~/.local/share/flatpak/exports/share",
    "/var/lib/flatpak/exports/share",
];

pub type Env = HashMap<String, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub stem: String,
    names: HashMap<String, String>,
    pub wm_class: String,
    pub listed: bool,
}

impl Entry {
    /// `Name[...]` in the first locale that has one, then plain `Name=`,
    /// then the id.
    pub fn name(&self, locales: &[String]) -> String {
        locales
            .iter()
            .find_map(|locale| self.names.get(locale))
            .or_else(|| self.names.get("").filter(|name| !name.is_empty()))
            .cloned()
            .unwrap_or_else(|| self.id.clone())
    }
}

fn expanded(dir: &str, env: &Env) -> PathBuf {
    match dir.strip_prefix("~/") {
        Some(rest) => PathBuf::from(env.get("HOME").map(String::as_str).unwrap_or("")).join(rest),
        None => PathBuf::from(dir),
    }
}

fn set<'a>(env: &'a Env, key: &str) -> Option<&'a str> {
    env.get(key).map(String::as_str).filter(|value| !value.is_empty())
}

/// `$XDG_DATA_HOME` first, then each of `$XDG_DATA_DIRS`, then the Flatpak
/// exports: the order that decides which file wins an id.
pub fn application_dirs(env: &Env) -> Vec<PathBuf> {
    let mut dirs = vec![set(env, "XDG_DATA_HOME").unwrap_or("~/.local/share").to_string()];
    dirs.extend(
        set(env, "XDG_DATA_DIRS")
            .unwrap_or("/usr/local/share:/usr/share")
            .split(':')
            .map(str::to_string),
    );
    dirs.extend(FLATPAK_EXPORTS.iter().map(|dir| dir.to_string()));
    let mut seen: Vec<PathBuf> = Vec::new();
    for dir in dirs.iter().filter(|dir| !dir.is_empty()) {
        let path = expanded(dir, env).join("applications");
        if !seen.contains(&path) {
            seen.push(path);
        }
    }
    seen
}

/// The `Name[...]` keys to try, most specific first (Desktop Entry spec):
/// `sr_RS@latin` gives `sr_RS@latin`, `sr_RS`, `sr@latin`, `sr`.
pub fn locales_for(env: &Env) -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
        .iter()
        .find_map(|key| set(env, key))
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let (base, modifier) = raw.split_once('@').unwrap_or((raw, ""));
    let base = base.split('.').next().unwrap_or("");
    if base.is_empty() || base == "C" || base == "POSIX" {
        return Vec::new();
    }
    let (language, country) = base.split_once('_').unwrap_or((base, ""));
    let mut keys = Vec::new();
    if !country.is_empty() && !modifier.is_empty() {
        keys.push(format!("{language}_{country}@{modifier}"));
    }
    if !country.is_empty() {
        keys.push(format!("{language}_{country}"));
    }
    if !modifier.is_empty() {
        keys.push(format!("{language}@{modifier}"));
    }
    keys.push(language.to_string());
    keys
}

/// The `[Desktop Entry]` group as fields. Other groups and comments are
/// passed over, and the first of a repeated key stands.
pub fn parse(text: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if let (true, Some((key, value))) = (in_entry, line.split_once('=')) {
            fields
                .entry(key.trim().to_string())
                .or_insert_with(|| value.trim().to_string());
        }
    }
    fields
}

fn entry(id: String, stem: String, fields: &HashMap<String, String>) -> Entry {
    let field = |key: &str| fields.get(key).map(String::as_str).unwrap_or("");
    let mut names = HashMap::from([(String::new(), field("Name").to_string())]);
    for (key, value) in fields {
        if let Some(locale) = key.strip_prefix("Name[").and_then(|rest| rest.strip_suffix(']')) {
            names.insert(locale.to_string(), value.clone());
        }
    }
    Entry {
        listed: field("Type") == "Application"
            && !field("NoDisplay").eq_ignore_ascii_case("true")
            && !field("Hidden").eq_ignore_ascii_case("true"),
        wm_class: field("StartupWMClass").to_string(),
        id,
        stem,
        names,
    }
}

fn desktop_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(listing) = std::fs::read_dir(dir) else {
        return;
    };
    for item in listing.flatten() {
        let path = item.path();
        if path.is_dir() {
            desktop_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "desktop") {
            found.push(path);
        }
    }
}

/// Every desktop file, one entry to an id, the earliest directory winning:
/// a file in `~/.local/share` shadows the system's of the same id.
pub fn scan(dirs: &[PathBuf]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for base in dirs {
        let mut files = Vec::new();
        desktop_files(base, &mut files);
        files.sort();
        for path in files {
            let Ok(relative) = path.strip_prefix(base) else {
                continue;
            };
            let id = relative
                .with_extension("")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("-");
            if seen.contains(&id) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            seen.insert(id.clone());
            entries.push(entry(id, stem, &parse(&String::from_utf8_lossy(&bytes))));
        }
    }
    entries
}

type Stamp = Vec<(PathBuf, Option<SystemTime>)>;

/// The scan, kept until a search directory changes. Naming the focused app
/// runs on every dictation, and a directory's modification time moves when
/// a file is installed in it or removed from it.
pub struct DesktopIndex {
    env: Env,
    cached: Mutex<(Option<Stamp>, Vec<Entry>)>,
}

impl DesktopIndex {
    pub fn from_environment() -> DesktopIndex {
        DesktopIndex::new(std::env::vars().collect())
    }

    pub fn new(env: Env) -> DesktopIndex {
        DesktopIndex {
            env,
            cached: Mutex::default(),
        }
    }

    fn fresh(&self) -> Vec<Entry> {
        let dirs = application_dirs(&self.env);
        let stamp: Stamp = dirs
            .iter()
            .map(|dir| {
                (
                    dir.clone(),
                    std::fs::metadata(dir)
                        .ok()
                        .filter(|found| found.is_dir())
                        .and_then(|found| found.modified().ok()),
                )
            })
            .collect();
        let mut cached = self.cached.lock().unwrap();
        if cached.0.as_ref() != Some(&stamp) {
            *cached = (Some(stamp), scan(&dirs));
        }
        cached.1.clone()
    }

    /// The id of the desktop file a `WM_CLASS` belongs to: its file name or
    /// its `StartupWMClass=` is the class, whatever the case. `wm_class` is
    /// instance then class, and the class is tried first because it is the
    /// stable half of the pair.
    pub fn resolve(&self, wm_class: &[&str]) -> Option<String> {
        let entries = self.fresh();
        wm_class
            .iter()
            .rev()
            .filter(|candidate| !candidate.is_empty())
            .find_map(|candidate| {
                entries
                    .iter()
                    .find(|entry| {
                        entry.stem.eq_ignore_ascii_case(candidate)
                            || (!entry.wm_class.is_empty() && entry.wm_class.eq_ignore_ascii_case(candidate))
                    })
                    .map(|entry| entry.id.clone())
            })
    }

    /// Every application a launcher would show, as `(name, id)`, by name.
    pub fn installed(&self) -> Vec<(String, String)> {
        let locales = locales_for(&self.env);
        let mut apps: Vec<(String, String)> = self
            .fresh()
            .iter()
            .filter(|entry| entry.listed)
            .map(|entry| (entry.name(&locales), entry.id.clone()))
            .collect();
        apps.sort_by_key(|(name, id)| (name.to_lowercase(), id.clone()));
        apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-desktop-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(file: &Path, text: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    #[test]
    fn the_users_directory_is_searched_first_and_none_twice() {
        let dirs = application_dirs(&env(&[
            ("HOME", "/home/me"),
            ("XDG_DATA_DIRS", "/usr/share::/home/me/.local/share:/opt/share"),
        ]));
        assert_eq!(
            dirs,
            [
                "/home/me/.local/share/applications",
                "/usr/share/applications",
                "/opt/share/applications",
                "/home/me/.local/share/flatpak/exports/share/applications",
                "/var/lib/flatpak/exports/share/applications",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn locales_run_from_the_most_specific_to_the_language() {
        type Case<'a> = (&'a [(&'a str, &'a str)], &'a [&'a str]);
        let cases: [Case; 5] = [
            (
                &[("LANG", "sr_RS.UTF-8@latin")],
                &["sr_RS@latin", "sr_RS", "sr@latin", "sr"],
            ),
            (&[("LANG", "de_DE.UTF-8")], &["de_DE", "de"]),
            (&[("LANG", "en_US"), ("LC_ALL", "fr")], &["fr"]),
            (&[("LANGUAGE", "pt_BR:en")], &["pt_BR", "pt"]),
            (&[("LANG", "C.UTF-8")], &[]),
        ];
        for (pairs, expected) in cases {
            assert_eq!(locales_for(&env(pairs)), expected, "{pairs:?}");
        }
    }

    #[test]
    fn only_the_desktop_entry_group_is_read_and_the_first_key_stands() {
        let fields = parse(
            "# a comment\n[Desktop Entry]\nName = Files\nName=Other\nName[de]=Dateien\n\n[Desktop Action new]\nName=New window\nExec=x\n",
        );
        assert_eq!(fields.get("Name").map(String::as_str), Some("Files"));
        assert_eq!(fields.get("Name[de]").map(String::as_str), Some("Dateien"));
        assert!(!fields.contains_key("Exec"));
    }

    #[test]
    fn apps_are_listed_by_name_with_their_ids_and_hidden_ones_are_left_out() {
        let home = scratch("listed");
        let system = scratch("listed-system");
        write(
            &home.join("applications/org.example.Zed.desktop"),
            "[Desktop Entry]\nType=Application\nName=Zed\nName[de]=Zett\n",
        );
        write(
            &home.join("applications/kde/konsole.desktop"),
            "[Desktop Entry]\nType=Application\nName=Konsole\n",
        );
        write(
            &system.join("applications/org.example.Zed.desktop"),
            "[Desktop Entry]\nType=Application\nName=Shadowed\n",
        );
        write(
            &system.join("applications/hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\nNoDisplay=true\n",
        );
        write(
            &system.join("applications/link.desktop"),
            "[Desktop Entry]\nType=Link\nName=A link\n",
        );
        write(
            &system.join("applications/nameless.desktop"),
            "[Desktop Entry]\nType=Application\n",
        );
        let written = ["kde-konsole", "nameless", "org.example.Zed", "hidden", "link"];
        let listed = |lang: &str| -> Vec<(String, String)> {
            DesktopIndex::new(env(&[
                ("HOME", "/nonexistent"),
                ("XDG_DATA_HOME", &home.to_string_lossy()),
                ("XDG_DATA_DIRS", &system.to_string_lossy()),
                ("LANG", lang),
            ]))
            .installed()
            .into_iter()
            .filter(|(_, id)| written.contains(&id.as_str()))
            .collect()
        };
        let pair = |name: &str, id: &str| (name.to_string(), id.to_string());
        assert_eq!(
            listed("en_US.UTF-8"),
            [
                pair("Konsole", "kde-konsole"),
                pair("nameless", "nameless"),
                pair("Zed", "org.example.Zed")
            ]
        );
        assert_eq!(listed("de_DE.UTF-8")[2], pair("Zett", "org.example.Zed"));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&system);
    }

    #[test]
    fn a_window_class_finds_its_desktop_file_by_name_or_by_startup_class() {
        let home = scratch("resolve");
        write(
            &home.join("applications/org.kde.konsole.desktop"),
            "[Desktop Entry]\nType=Application\nName=Konsole\nStartupWMClass=konsole\n",
        );
        write(
            &home.join("applications/firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\n",
        );
        let index = DesktopIndex::new(env(&[
            ("HOME", "/nonexistent"),
            ("XDG_DATA_HOME", &home.to_string_lossy()),
            ("XDG_DATA_DIRS", "/nonexistent"),
        ]));
        assert_eq!(
            index.resolve(&["konsole", "Konsole"]).as_deref(),
            Some("org.kde.konsole")
        );
        assert_eq!(
            index.resolve(&["Navigator", "Firefox"]).as_deref(),
            Some("firefox")
        );
        assert_eq!(index.resolve(&["cadent-nowhere", "Cadent-Nowhere"]), None);
        assert_eq!(index.resolve(&["", ""]), None);
        write(
            &home.join("applications/cadent-nowhere.desktop"),
            "[Desktop Entry]\nType=Application\nName=Nowhere\n",
        );
        let touched = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let _ = std::fs::File::open(home.join("applications")).and_then(|dir| dir.set_modified(touched));
        assert_eq!(
            index.resolve(&["cadent-nowhere", "Cadent-Nowhere"]).as_deref(),
            Some("cadent-nowhere")
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
