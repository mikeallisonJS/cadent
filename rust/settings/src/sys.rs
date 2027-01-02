//! What a window asks of the OS that the toolkit does not do: the local
//! time, the system's contrast, text size and animation settings, showing a
//! file, asking for one, and how big the screen and the memory are.
//!
//! Each OS has a half of its own below. Where a desktop does not say, the
//! answer is a plain one that keeps the windows working.

use std::path::{Path, PathBuf};

/// A date and a time as history shows them: `2026-03-14 09:05`.
pub fn stamp(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// Seconds since 1970 as the local date and time.
#[cfg(windows)]
pub fn local_stamp(ts: f64) -> String {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = ((ts.max(0.0) + 11_644_473_600.0) * 10_000_000.0) as u64;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        if FileTimeToSystemTime(&file_time, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return String::new();
        }
    }
    stamp(
        local.wYear as i32,
        local.wMonth as u32,
        local.wDay as u32,
        local.wHour as u32,
        local.wMinute as u32,
    )
}

#[cfg(unix)]
pub fn local_stamp(ts: f64) -> String {
    let seconds = ts.max(0.0) as libc::time_t;
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&seconds, &mut parts) }.is_null() {
        return String::new();
    }
    stamp(
        parts.tm_year + 1900,
        parts.tm_mon as u32 + 1,
        parts.tm_mday as u32,
        parts.tm_hour as u32,
        parts.tm_min as u32,
    )
}

/// The system's own colours while a contrast theme is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemColors {
    pub window: u32,
    pub window_text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub hotlight: u32,
    pub gray_text: u32,
    pub button_face: u32,
    pub button_text: u32,
}

/// What the system asks of an app's looks, read when a window opens and
/// again while it is open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    /// Whether apps are asked to be light. `None` where nothing says.
    pub light: Option<bool>,
    pub contrast: Option<SystemColors>,
    /// The system's text size, 1.0 to 2.25.
    pub text_scale: f32,
    pub animations: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            light: None,
            contrast: None,
            text_scale: 1.0,
            animations: true,
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::GetSysColor;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETWORKAREA,
    };

    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn registry_number(key: &str, value: &str) -> Option<u32> {
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(value).as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut _,
                &mut size,
            )
        };
        (status == 0).then_some(data)
    }

    /// `COLORREF` is blue-green-red; colours here are red-green-blue.
    fn color(index: i32) -> u32 {
        let bgr = unsafe { GetSysColor(index) };
        ((bgr & 0xFF) << 16) | (bgr & 0xFF00) | ((bgr >> 16) & 0xFF)
    }

    fn contrast() -> Option<SystemColors> {
        let mut info = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            dwFlags: 0,
            lpszDefaultScheme: std::ptr::null_mut(),
        };
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, &mut info as *mut _ as *mut _, 0)
        };
        (ok != 0 && info.dwFlags & HCF_HIGHCONTRASTON != 0).then(|| SystemColors {
            window: color(5),
            window_text: color(8),
            highlight: color(13),
            highlight_text: color(14),
            hotlight: color(26),
            gray_text: color(17),
            button_face: color(15),
            button_text: color(18),
        })
    }

    pub fn appearance() -> Appearance {
        let mut animations: i32 = 1;
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut animations as *mut i32 as *mut _,
                0,
            )
        };
        Appearance {
            light: registry_number(
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme",
            )
            .map(|value| value != 0),
            contrast: contrast(),
            text_scale: registry_number(r"Software\Microsoft\Accessibility", "TextScaleFactor")
                .map(|percent| (percent as f32 / 100.0).clamp(1.0, 2.25))
                .unwrap_or(1.0),
            animations: animations != 0,
        }
    }

    pub fn work_area_aspect() -> Option<f64> {
        let mut area = windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as *mut _, 0) };
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        (ok != 0 && width > 0 && height > 0).then(|| width as f64 / height as f64)
    }

    pub fn ram_gb() -> Option<f64> {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then(|| status.ullTotalPhys as f64 / 1e9)
    }

    pub fn open(path: &Path) {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                wide("open").as_ptr(),
                wide(&path.to_string_lossy()).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
    }

    pub fn choose_gguf(start: &Path) -> Option<PathBuf> {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
        };
        let mut file = [0u16; 1024];
        let filter: Vec<u16> = "GGUF models (*.gguf)\0*.gguf\0All files (*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide("Choose a cleanup model");
        let start = wide(&start.to_string_lossy());
        let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = file.as_mut_ptr();
        dialog.nMaxFile = file.len() as u32;
        dialog.lpstrInitialDir = start.as_ptr();
        dialog.lpstrTitle = title.as_ptr();
        dialog.Flags = OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
            return None;
        }
        let length = file.iter().position(|unit| *unit == 0).unwrap_or(0);
        (length > 0).then(|| PathBuf::from(String::from_utf16_lossy(&file[..length])))
    }
}

/// macOS, asked through AppKit, which the window's own toolkit has loaded
/// already. There is no system text size an app can read: Qt's device pixel
/// ratio covers display scaling in today's app, and the window's scale
/// factor covers it here.
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSColor, NSColorSpace, NSOpenPanel, NSScreen, NSWorkspace};
    use objc2_foundation::{NSArray, NSString, NSUserDefaults, NSURL};

    /// One of the system's colours as `0xRRGGBB`, in the appearance the
    /// app is drawing with.
    fn rgb(color: &NSColor) -> Option<u32> {
        let srgb = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let part = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        Some(part(srgb.redComponent()) << 16 | part(srgb.greenComponent()) << 8 | part(srgb.blueComponent()))
    }

    /// With Increase Contrast on, the window draws in the system's own
    /// colours, as today's app does when Qt reports a contrast preference.
    fn contrast() -> Option<SystemColors> {
        if !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast() {
            return None;
        }
        Some(SystemColors {
            window: rgb(&NSColor::windowBackgroundColor())?,
            window_text: rgb(&NSColor::labelColor())?,
            highlight: rgb(&NSColor::selectedContentBackgroundColor())?,
            highlight_text: rgb(&NSColor::alternateSelectedControlTextColor())?,
            hotlight: rgb(&NSColor::linkColor())?,
            gray_text: rgb(&NSColor::disabledControlTextColor())?,
            button_face: rgb(&NSColor::controlColor())?,
            button_text: rgb(&NSColor::controlTextColor())?,
        })
    }

    pub fn appearance() -> Appearance {
        let style =
            NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleInterfaceStyle"));
        Appearance {
            light: Some(!style.is_some_and(|style| style.to_string() == "Dark")),
            contrast: contrast(),
            text_scale: 1.0,
            animations: !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        }
    }

    pub fn work_area_aspect() -> Option<f64> {
        let area = NSScreen::mainScreen(MainThreadMarker::new()?)?.visibleFrame();
        (area.size.width > 0.0 && area.size.height > 0.0).then_some(area.size.width / area.size.height)
    }

    pub fn ram_gb() -> Option<f64> {
        let mut bytes: u64 = 0;
        let mut size = std::mem::size_of::<u64>();
        let read = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                &mut bytes as *mut u64 as *mut libc::c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (read == 0 && bytes > 0).then_some(bytes as f64 / 1e9)
    }

    /// The system's own open panel, limited to GGUF files.
    pub fn choose_gguf(start: &Path) -> Option<PathBuf> {
        let panel = NSOpenPanel::openPanel(MainThreadMarker::new()?);
        panel.setCanChooseFiles(true);
        panel.setAllowsMultipleSelection(false);
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[&*NSString::from_str("gguf")])));
        let folder = if start.is_dir() {
            Some(start)
        } else {
            start.parent()
        };
        if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
            panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(
                &folder.to_string_lossy(),
            ))));
        }
        const CHOSEN: isize = 1;
        if panel.runModal() != CHOSEN {
            return None;
        }
        Some(PathBuf::from(panel.URL()?.path()?.to_string()))
    }
}

/// Linux, asked through the desktop's Settings portal on one connection the
/// window makes the first time it asks, and that the portal then keeps
/// fresh. The connection is made on a thread of its own, because a desktop
/// whose portal is slow to start must not hold the window back: the first
/// look waits a moment for it and goes on with the plain answers, and a
/// later look has the desktop's.
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use cadent::platform::desktop_settings::{
        DesktopSettings, Snapshot, KDE_BUTTON_COLORS, KDE_SELECTION_COLORS, KDE_WINDOW_COLORS,
    };
    use std::sync::{mpsc, OnceLock};
    use std::time::Duration;

    const FIRST_ANSWER_WAIT: Duration = Duration::from_millis(300);
    const PORTAL_START_WAIT: Duration = Duration::from_secs(15);
    /// How long a dialog asked for before its window exists waits to learn
    /// which window that is.
    const WINDOW_WAIT: Duration = Duration::from_secs(2);

    /// What a contrast setting draws with on a desktop that publishes no
    /// colours of its own, as GNOME does not: black on white, or the
    /// reverse where the desktop asks apps to be dark.
    pub const CONTRAST_ON_LIGHT: SystemColors = SystemColors {
        window: 0xffffff,
        window_text: 0x000000,
        highlight: 0x00397a,
        highlight_text: 0xffffff,
        hotlight: 0x0000c8,
        gray_text: 0x4d4d4d,
        button_face: 0xffffff,
        button_text: 0x000000,
    };
    pub const CONTRAST_ON_DARK: SystemColors = SystemColors {
        window: 0x000000,
        window_text: 0xffffff,
        highlight: 0x9cd8ff,
        highlight_text: 0x000000,
        hotlight: 0xffff00,
        gray_text: 0xc0c0c0,
        button_face: 0x000000,
        button_text: 0xffffff,
    };

    /// The connection, once the attempt to make it has ended: `None` inside
    /// is a session with no bus to ask.
    static DESKTOP: OnceLock<Option<DesktopSettings>> = OnceLock::new();

    fn connect_once() {
        static ASKED: OnceLock<()> = OnceLock::new();
        ASKED.get_or_init(|| {
            let (answered, answer) = mpsc::channel();
            let _ = std::thread::Builder::new()
                .name("cadent-desktop-settings".into())
                .spawn(move || {
                    let found = DesktopSettings::connect()
                        .map_err(|e| cadent::info!("no desktop settings: {e}"))
                        .ok();
                    let _ = DESKTOP.set(found);
                    let _ = answered.send(());
                });
            let _ = answer.recv_timeout(FIRST_ANSWER_WAIT);
        });
    }

    fn desktop() -> Option<&'static DesktopSettings> {
        connect_once();
        DESKTOP.get().and_then(Option::as_ref)
    }

    /// The connection, waited for. Only for a thread that may wait.
    fn desktop_within(patience: Duration) -> Option<&'static DesktopSettings> {
        connect_once();
        let deadline = std::time::Instant::now() + patience;
        while DESKTOP.get().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        DESKTOP.get().and_then(Option::as_ref)
    }

    /// Plasma publishes its colour scheme, so a contrast scheme there is
    /// drawn in its own colours. Any it leaves out come from the fixed set.
    fn contrast(snapshot: &Snapshot) -> SystemColors {
        let plain = if snapshot.light() == Some(false) {
            CONTRAST_ON_DARK
        } else {
            CONTRAST_ON_LIGHT
        };
        let plasma =
            |group: &str, key: &str, otherwise: u32| snapshot.kde_color(group, key).unwrap_or(otherwise);
        SystemColors {
            window: plasma(KDE_WINDOW_COLORS, "BackgroundNormal", plain.window),
            window_text: plasma(KDE_WINDOW_COLORS, "ForegroundNormal", plain.window_text),
            highlight: plasma(KDE_SELECTION_COLORS, "BackgroundNormal", plain.highlight),
            highlight_text: plasma(KDE_SELECTION_COLORS, "ForegroundNormal", plain.highlight_text),
            hotlight: plasma(KDE_WINDOW_COLORS, "ForegroundLink", plain.hotlight),
            gray_text: plasma(KDE_WINDOW_COLORS, "ForegroundInactive", plain.gray_text),
            button_face: plasma(KDE_BUTTON_COLORS, "BackgroundNormal", plain.button_face),
            button_text: plasma(KDE_BUTTON_COLORS, "ForegroundNormal", plain.button_text),
        }
    }

    pub fn looks(snapshot: &Snapshot) -> Appearance {
        Appearance {
            light: snapshot.light(),
            contrast: snapshot.high_contrast().then(|| contrast(snapshot)),
            text_scale: (snapshot.text_scale() as f32).clamp(1.0, 2.25),
            animations: snapshot.animations(),
        }
    }

    pub fn appearance() -> Appearance {
        desktop()
            .map(|desktop| looks(&desktop.snapshot()))
            .unwrap_or_default()
    }

    /// `MemTotal:       32786120 kB`, as `/proc/meminfo` has it.
    pub fn ram_gb_in(meminfo: &str) -> Option<f64> {
        let line = meminfo.lines().find_map(|line| line.strip_prefix("MemTotal:"))?;
        let kibibytes: f64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
        (kibibytes > 0.0).then_some(kibibytes * 1024.0 / 1e9)
    }

    pub fn ram_gb() -> Option<f64> {
        ram_gb_in(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }

    /// The window a dialog is over, as the portal wants it named. Empty
    /// until the window says, and where it has no such name.
    pub static PARENT: OnceLock<String> = OnceLock::new();

    /// The asking is done on a thread of its own, since a portal that is
    /// only now being started can take seconds to answer its first caller.
    pub fn choose_gguf_later(start: &Path, on_chosen: impl FnOnce(PathBuf) + Send + 'static) {
        let start = start.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("cadent-file-dialog".into())
            .spawn(move || {
                let Some(desktop) = desktop_within(PORTAL_START_WAIT) else {
                    cadent::info!("no file dialog: the desktop's portal was not reached");
                    return;
                };
                let asked = std::time::Instant::now();
                while PARENT.get().is_none() && asked.elapsed() < WINDOW_WAIT {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let asked = desktop.choose_file(
                    PARENT.get().map(String::as_str).unwrap_or(""),
                    "Choose a cleanup model",
                    "GGUF models",
                    "*.gguf",
                    &start,
                    on_chosen,
                );
                if let Err(e) = asked {
                    cadent::info!("no file dialog: {e}");
                }
            });
    }
}

pub fn appearance() -> Appearance {
    #[cfg(windows)]
    return windows::appearance();
    #[cfg(target_os = "macos")]
    return mac::appearance();
    #[cfg(target_os = "linux")]
    return linux::appearance();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    Appearance::default()
}

/// Width over height of the screen's work area, or a common screen's where
/// the platform has not said. Linux does not say: Wayland tells a client
/// nothing of the work area, and the map this shapes is only shown where
/// there is an overlay to move, which on Linux is X11.
pub fn work_area_aspect() -> f64 {
    #[cfg(windows)]
    if let Some(aspect) = windows::work_area_aspect() {
        return aspect;
    }
    #[cfg(target_os = "macos")]
    if let Some(aspect) = mac::work_area_aspect() {
        return aspect;
    }
    16.0 / 9.0
}

pub fn ram_gb() -> Option<f64> {
    #[cfg(windows)]
    return windows::ram_gb();
    #[cfg(target_os = "macos")]
    return mac::ram_gb();
    #[cfg(target_os = "linux")]
    return linux::ram_gb();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    None
}

/// Only Cadent's own files are ever opened: a link in a window must not
/// become a way to start anything else.
pub fn is_cadent_file(path: &Path, data_dir: &Path) -> bool {
    path.parent() == Some(data_dir)
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

/// Show a file in whatever the user edits such files with.
pub fn open(path: &Path, data_dir: &Path) {
    if !is_cadent_file(path, data_dir) || !path.is_file() {
        return;
    }
    #[cfg(windows)]
    windows::open(path);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// The folder of licence texts beside the program, where a package put one.
pub fn licences_dir() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let beside = folder.join("licenses");
    if beside.is_dir() {
        return Some(beside);
    }
    let in_bundle = folder.parent()?.join("Resources/licenses");
    (cfg!(target_os = "macos") && in_bundle.is_dir()).then_some(in_bundle)
}

/// Show that folder in the system's file manager.
pub fn open_licences() {
    let Some(folder) = licences_dir() else {
        return;
    };
    #[cfg(windows)]
    windows::open(&folder);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&folder).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(&folder).spawn();
}

/// Ask for a GGUF file, in a dialog that holds the window until it is
/// answered. `None` when the user backs out, and where the platform has no
/// such dialog.
#[cfg(not(target_os = "linux"))]
pub fn choose_gguf(start: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    return windows::choose_gguf(start);
    #[cfg(target_os = "macos")]
    return mac::choose_gguf(start);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = start;
        None
    }
}

/// Name the window that dialogs are over, once it exists.
#[cfg(target_os = "linux")]
pub fn dialogs_belong_to(parent: String) {
    let _ = linux::PARENT.set(parent);
}

/// Ask for a GGUF file in the desktop's own dialog, which on Linux belongs
/// to another process and cannot be waited for: a window that stops
/// answering its compositor while a dialog is open is taken for hung. This
/// returns at once, and `on_chosen` runs on another thread if a file is
/// chosen.
#[cfg(target_os = "linux")]
pub fn choose_gguf_later(start: &Path, on_chosen: impl FnOnce(PathBuf) + Send + 'static) {
    linux::choose_gguf_later(start, on_chosen);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_padded_and_sorts_as_text() {
        assert_eq!(stamp(2026, 3, 4, 9, 5), "2026-03-04 09:05");
        assert!(stamp(2026, 3, 4, 9, 5) < stamp(2026, 11, 4, 9, 5));
    }

    #[test]
    fn the_local_time_of_a_moment_has_the_stamps_shape() {
        let text = local_stamp(1_767_225_600.0);
        assert_eq!(text.len(), 16, "{text}");
        assert!(
            text.starts_with("2025-12-31") || text.starts_with("2026-01-01"),
            "{text}"
        );
    }

    #[test]
    fn only_json_files_in_the_data_directory_are_opened() {
        let data = Path::new("/data/Cadent");
        assert!(is_cadent_file(&data.join("config.json"), data));
        assert!(is_cadent_file(&data.join("vocabulary.JSON"), data));
        assert!(!is_cadent_file(&data.join("run.bat"), data));
        assert!(!is_cadent_file(Path::new("/elsewhere/config.json"), data));
        assert!(!is_cadent_file(&data.join("sub").join("config.json"), data));
    }

    #[cfg(target_os = "linux")]
    mod on_linux {
        use super::super::linux::{looks, ram_gb_in, CONTRAST_ON_DARK, CONTRAST_ON_LIGHT};
        use super::super::*;
        use crate::theme::contrast_ratio;
        use cadent::platform::desktop_settings::{
            Plain, Snapshot, APPEARANCE, GNOME_INTERFACE, KDE_GLOBALS, KDE_SELECTION_COLORS,
            KDE_WINDOW_COLORS,
        };

        fn snapshot(entries: &[(&str, &str, Plain)]) -> Snapshot {
            let mut snapshot = Snapshot::default();
            for (namespace, key, value) in entries {
                snapshot.set(namespace, key, value.clone());
            }
            snapshot
        }

        #[test]
        fn a_desktop_that_says_nothing_gets_the_plain_look() {
            assert_eq!(looks(&Snapshot::default()), Appearance::default());
        }

        #[test]
        fn the_desktops_scheme_text_size_and_motion_reach_the_window() {
            let gnome = looks(&snapshot(&[
                (APPEARANCE, "color-scheme", Plain::Number(2.0)),
                (APPEARANCE, "reduced-motion", Plain::Number(1.0)),
                (GNOME_INTERFACE, "text-scaling-factor", Plain::Number(1.5)),
            ]));
            assert_eq!(gnome.light, Some(true));
            assert_eq!(gnome.text_scale, 1.5);
            assert!(!gnome.animations);
            assert_eq!(gnome.contrast, None);
            let huge = looks(&snapshot(&[(
                GNOME_INTERFACE,
                "text-scaling-factor",
                Plain::Number(3.0),
            )]));
            assert_eq!(huge.text_scale, 2.25);
            let plasma = looks(&snapshot(&[
                (APPEARANCE, "color-scheme", Plain::Number(1.0)),
                (KDE_GLOBALS, "AnimationDurationFactor", Plain::Text("0".into())),
            ]));
            assert_eq!(plasma.light, Some(false));
            assert!(!plasma.animations);
        }

        #[test]
        fn contrast_without_colours_is_black_and_white_the_way_round_the_desktop_asks() {
            let contrast = |scheme: f64| {
                looks(&snapshot(&[
                    (APPEARANCE, "contrast", Plain::Number(1.0)),
                    (APPEARANCE, "color-scheme", Plain::Number(scheme)),
                ]))
                .contrast
            };
            assert_eq!(contrast(0.0), Some(CONTRAST_ON_LIGHT));
            assert_eq!(contrast(2.0), Some(CONTRAST_ON_LIGHT));
            assert_eq!(contrast(1.0), Some(CONTRAST_ON_DARK));
        }

        #[test]
        fn contrast_on_plasma_is_drawn_in_plasmas_own_colours() {
            let colors = looks(&snapshot(&[
                (APPEARANCE, "contrast", Plain::Number(1.0)),
                (APPEARANCE, "color-scheme", Plain::Number(1.0)),
                (
                    KDE_WINDOW_COLORS,
                    "BackgroundNormal",
                    Plain::Text("10,10,10".into()),
                ),
                (
                    KDE_WINDOW_COLORS,
                    "ForegroundNormal",
                    Plain::Text("255,255,0".into()),
                ),
                (
                    KDE_SELECTION_COLORS,
                    "BackgroundNormal",
                    Plain::Text("#00ff00".into()),
                ),
            ]))
            .contrast
            .unwrap();
            assert_eq!(colors.window, 0x0A0A0A);
            assert_eq!(colors.window_text, 0xFFFF00);
            assert_eq!(colors.highlight, 0x00FF00);
            assert_eq!(colors.highlight_text, CONTRAST_ON_DARK.highlight_text);
            assert_eq!(colors.button_face, CONTRAST_ON_DARK.button_face);
        }

        #[test]
        fn the_fixed_contrast_colours_read_against_each_other() {
            for colors in [CONTRAST_ON_LIGHT, CONTRAST_ON_DARK] {
                for (ink, paper) in [
                    (colors.window_text, colors.window),
                    (colors.highlight_text, colors.highlight),
                    (colors.hotlight, colors.window),
                    (colors.gray_text, colors.window),
                    (colors.button_text, colors.button_face),
                    (colors.highlight, colors.window),
                ] {
                    assert!(contrast_ratio(ink, paper) >= 7.0, "{ink:06x} on {paper:06x}");
                }
            }
        }

        #[test]
        fn memory_is_read_from_the_kernels_own_line() {
            let gb = ram_gb_in("MemFree:  12 kB\nMemTotal:       32786120 kB\nMemAvailable: 1 kB\n").unwrap();
            assert!((gb - 33.573).abs() < 0.001, "{gb}");
            assert_eq!(ram_gb_in("MemTotal: lots kB\n"), None);
            assert_eq!(ram_gb_in(""), None);
            assert!(ram_gb().is_some_and(|gb| gb > 0.1));
        }
    }

    #[test]
    fn the_system_is_asked_without_failing() {
        let looks = appearance();
        assert!((1.0..=2.25).contains(&looks.text_scale));
        assert!(work_area_aspect() > 0.2);
    }
}
