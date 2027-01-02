//! Which app is in front, whether Cadent may send it input, and why not.

use super::ffi::{AXIsProcessTrusted, CGSessionCopyCurrentDictionary, IsSecureEventInputEnabled};
use crate::platform::FocusedApp;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

pub const UNKNOWN_APP: &str = "unknown";

pub const ACCESSIBILITY_MISSING: &str =
    "Cadent needs the Accessibility permission (System Settings → Privacy & Security → Accessibility)";

/// The one health check (ADR 0002): macOS answers a missing grant with
/// silence, so nothing else says whether the hotkey and the paste work.
/// Whether macOS lets this process type and listen for keys. A test says it
/// does not with `CADENT_TEST_NO_ACCESSIBILITY`, since the grant itself is
/// the user's to give and to take away.
pub fn accessibility_granted() -> bool {
    std::env::var_os("CADENT_TEST_NO_ACCESSIBILITY").is_none() && unsafe { AXIsProcessTrusted() != 0 }
}

pub fn secure_input_enabled() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// The identity ladder of ADR 0004: bundle identifier, then the executable's
/// name for a process with no bundle.
pub(crate) fn identity(app: &NSRunningApplication) -> String {
    if let Some(bundle_id) = app.bundleIdentifier().filter(|id| id.length() > 0) {
        return bundle_id.to_string();
    }
    app.executableURL()
        .and_then(|url| url.lastPathComponent())
        .map(|name| name.to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| UNKNOWN_APP.to_string())
}

pub(crate) fn frontmost() -> Option<Retained<NSRunningApplication>> {
    NSWorkspace::sharedWorkspace().frontmostApplication()
}

/// A number from the login session's own description of itself.
fn session_number(key: &str) -> Option<i32> {
    let session = unsafe { CGSessionCopyCurrentDictionary() } as *mut NSDictionary<NSString, AnyObject>;
    let session = unsafe { Retained::from_raw(session) }?;
    session
        .objectForKey(&NSString::from_str(key))
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .map(|number| number.intValue())
}

pub fn screen_locked() -> bool {
    autoreleasepool(|_| session_number("CGSSessionScreenIsLocked").unwrap_or(0) != 0)
}

fn secure_input_culprit() -> String {
    let pid = session_number("kCGSSessionSecureInputPID").unwrap_or(0);
    if pid == 0 {
        return "another app".into();
    }
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .and_then(|app| app.localizedName().or_else(|| app.bundleIdentifier()))
        .map(|name| name.to_string())
        .unwrap_or_else(|| format!("pid {pid}"))
}

/// Why keys sent now would go nowhere: an app has secure keyboard input on,
/// as a password field does. Names the app.
pub fn secure_input_notice() -> Option<String> {
    secure_input_enabled()
        .then(|| autoreleasepool(|_| format!("secure keyboard input is on ({})", secure_input_culprit())))
}

pub struct DarwinFocusedApp;

impl FocusedApp for DarwinFocusedApp {
    fn name(&self) -> String {
        autoreleasepool(|_| {
            frontmost()
                .map(|app| identity(&app))
                .unwrap_or_else(|| UNKNOWN_APP.to_string())
        })
    }

    fn permission_granted(&self) -> bool {
        accessibility_granted()
    }

    /// The apps a person can see and aim at (ADR 0004): those with a Dock
    /// icon, by name, each with the identity an override is keyed by.
    fn running_apps(&self) -> Vec<(String, String)> {
        autoreleasepool(|_| {
            let mut apps: Vec<(String, String)> = NSWorkspace::sharedWorkspace()
                .runningApplications()
                .iter()
                .filter(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular)
                .map(|app| (identity(&app), app.localizedName()))
                .filter(|(identity, _)| identity != UNKNOWN_APP)
                .map(|(identity, name)| {
                    (
                        name.map(|n| n.to_string()).unwrap_or_else(|| identity.clone()),
                        identity,
                    )
                })
                .collect();
            apps.sort_by_key(|(name, _)| name.to_lowercase());
            apps
        })
    }

    fn injection_blocked(&self) -> Option<String> {
        if !accessibility_granted() {
            return Some(ACCESSIBILITY_MISSING.to_string());
        }
        secure_input_notice()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_a_bundle_id_or_the_sentinel() {
        let name = DarwinFocusedApp.name();
        assert!(!name.is_empty());
    }

    #[test]
    fn this_process_has_no_bundle_so_it_is_named_by_its_executable() {
        let me = NSRunningApplication::currentApplication();
        let name = identity(&me);
        assert!(!name.is_empty() && !name.contains('/'), "{name}");
    }

    #[test]
    fn the_running_apps_are_named_and_keyed_and_in_order() {
        let apps = DarwinFocusedApp.running_apps();
        assert!(apps
            .iter()
            .all(|(name, identity)| !name.is_empty() && !identity.is_empty()));
        let names: Vec<String> = apps.iter().map(|(name, _)| name.to_lowercase()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }

    #[test]
    fn injection_blocked_answers_without_failing() {
        let blocked = DarwinFocusedApp.injection_blocked();
        assert!(blocked.map(|why| !why.is_empty()).unwrap_or(true));
        assert_eq!(DarwinFocusedApp.permission_granted(), accessibility_granted());
        let _ = secure_input_enabled();
    }
}
