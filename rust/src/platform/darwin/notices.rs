//! Notices in Notification Center, which is where today's app puts them.
//!
//! macOS gives Notification Center to an app bundle and to nothing else, so a
//! bare executable keeps its notices in the log. The first notice asks macOS
//! for leave to show them; the answer is the user's and is asked for once.
//! Each notice stays in Notification Center until it is cleared, so one
//! that arrives just after another does not take its place. A click on any
//! of them is handed to the resident, which opens where the last one leads.

use crate::platform::Asked;
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread};
use objc2_foundation::{NSBundle, NSError, NSObject, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Once, OnceLock};

/// Each notice's name starts with this and ends with its number, so that a
/// new one is filed beside the old ones.
const NOTICE: &str = "cadent-notice";

static COUNT: AtomicU64 = AtomicU64::new(0);

type Hearer = Box<dyn Fn(Asked) + Send + Sync>;

static HEARER: OnceLock<Hearer> = OnceLock::new();
static DELEGATE: Once = Once::new();
static REFUSED: Once = Once::new();

/// Hear a click on the last notice.
pub fn on_asked(heard: impl Fn(Asked) + Send + Sync + 'static) {
    let _ = HEARER.set(Box::new(heard));
}

/// Where a notice goes besides the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    NotificationCenter,
    LogOnly,
}

/// A bundle has Notification Center; a bare executable does not, and asking
/// for it there raises an exception. `kept_quiet` is a test's way to launch
/// the bundle without raising the question only its user may answer.
pub fn route(bundle_id: Option<&str>, kept_quiet: bool) -> Route {
    match bundle_id {
        Some(id) if !id.is_empty() && !kept_quiet => Route::NotificationCenter,
        _ => Route::LogOnly,
    }
}

fn route_here() -> Route {
    let bundle_id = NSBundle::mainBundle().bundleIdentifier().map(|id| id.to_string());
    route(
        bundle_id.as_deref(),
        std::env::var_os("CADENT_TEST_QUIET_NOTICES").is_some(),
    )
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "CadentNoticeDelegate"]
    struct NoticeDelegate;

    unsafe impl NSObjectProtocol for NoticeDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NoticeDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            _response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            if let Some(heard) = HEARER.get() {
                heard(Asked::Notice);
            }
            done.call(());
        }
    }
);

fn listen_for_clicks(center: &UNUserNotificationCenter) {
    DELEGATE.call_once(|| {
        let delegate: Retained<NoticeDelegate> = unsafe { msg_send![NoticeDelegate::alloc(), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
    });
}

/// Show a notice, when this process is a bundle that may. Returns whether
/// it was handed to macOS.
pub fn post(title: &str, body: &str) -> bool {
    if route_here() == Route::LogOnly {
        return false;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    listen_for_clicks(&center);
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&format!("{NOTICE}-{}", COUNT.fetch_add(1, Ordering::Relaxed))),
        &content,
        None,
    );
    let adder = center.clone();
    let answered = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        if !granted.as_bool() {
            REFUSED.call_once(|| {
                crate::warn!("notices: macOS is not showing Cadent's notifications; they stay in the log")
            });
            return;
        }
        let added = RcBlock::new(|error: *mut NSError| {
            if let Some(error) = unsafe { error.as_ref() } {
                crate::warn!("notices: {}", error.localizedDescription());
            }
        });
        adder.addNotificationRequest_withCompletionHandler(&request, Some(&added));
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answered);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bundle_that_was_not_told_to_keep_quiet_uses_notification_center() {
        assert_eq!(
            route(Some("com.mikeallisonjs.cadent-rs"), false),
            Route::NotificationCenter
        );
        assert_eq!(route(Some("com.mikeallisonjs.cadent-rs"), true), Route::LogOnly);
        assert_eq!(route(None, false), Route::LogOnly);
        assert_eq!(route(Some(""), false), Route::LogOnly);
    }

    #[test]
    fn a_test_process_is_no_bundle_and_hands_macos_nothing() {
        assert!(!post("Cadent", "a notice from a test"));
    }
}
