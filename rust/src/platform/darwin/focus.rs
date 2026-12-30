//! Which app is in front, whether Cadent may send it input, and why not.

use super::ffi::{AXIsProcessTrusted, CGSessionCopyCurrentDictionary, IsSecureEventInputEnabled};
use crate::platform::FocusedApp;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

pub const UNKNOWN_APP: &str = "unknown";

pub const ACCESSIBILITY_MISSING: &str =
    "Cadent needs the Accessibility permission (System Settings → Privacy & Security → Accessibility)";

/// The one health check (ADR 0002): macOS answers a missing grant with
/// silence, so nothing else says whether the hotkey and the paste work.
pub fn accessibility_granted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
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

    fn permission_name(&self) -> &'static str {
        "the Accessibility permission"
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
    fn injection_blocked_answers_without_failing() {
        let blocked = DarwinFocusedApp.injection_blocked();
        assert!(blocked.map(|why| !why.is_empty()).unwrap_or(true));
        assert_eq!(DarwinFocusedApp.permission_granted(), accessibility_granted());
        let _ = secure_input_enabled();
    }
}
