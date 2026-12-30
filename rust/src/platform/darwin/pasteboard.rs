//! The general pasteboard: text in and out, a marker that keeps a transcript
//! out of clipboard managers, and the change count that guards the restore.

use crate::platform::Clipboard;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSArray, NSString};

/// <http://nspasteboard.org>: clipboard managers skip an item carrying it.
pub(crate) const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";

pub struct DarwinClipboard;

impl Clipboard for DarwinClipboard {
    fn get_text(&self) -> Option<String> {
        autoreleasepool(|_| {
            let text = unsafe { NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString) };
            text.map(|text| text.to_string())
        })
    }

    fn set_text(&self, text: &str, exclude_from_history: bool) -> Result<(), String> {
        autoreleasepool(|_| unsafe {
            let pasteboard = NSPasteboard::generalPasteboard();
            let transient = NSString::from_str(TRANSIENT_TYPE);
            let mut types = vec![NSPasteboardTypeString];
            if exclude_from_history {
                types.push(&transient);
            }
            pasteboard.declareTypes_owner(&NSArray::from_slice(&types), None);
            if !pasteboard.setString_forType(&NSString::from_str(text), NSPasteboardTypeString) {
                return Err("the pasteboard refused the text".to_string());
            }
            if exclude_from_history {
                pasteboard.setString_forType(&NSString::new(), &transient);
            }
            Ok(())
        })
    }

    fn sequence_number(&self) -> u64 {
        NSPasteboard::generalPasteboard().changeCount() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types() -> Vec<String> {
        NSPasteboard::generalPasteboard()
            .types()
            .map(|types| types.iter().map(|t| t.to_string()).collect())
            .unwrap_or_default()
    }

    /// One test, because the pasteboard is the user's and tests run in
    /// parallel: it is read first and put back last.
    #[test]
    #[ignore = "writes the real pasteboard, and puts it back"]
    fn the_pasteboard_round_trips_marks_and_counts() {
        let clipboard = DarwinClipboard;
        let saved = clipboard.get_text();

        clipboard.set_text("cadent-roundtrip ✓ 𝄞", false).unwrap();
        assert_eq!(clipboard.get_text().as_deref(), Some("cadent-roundtrip ✓ 𝄞"));

        let before = clipboard.sequence_number();
        clipboard.set_text("first", true).unwrap();
        let after_ours = clipboard.sequence_number();
        assert!(after_ours > before);
        assert!(types().iter().any(|t| t == TRANSIENT_TYPE));

        clipboard.set_text("second", false).unwrap();
        assert!(clipboard.sequence_number() > after_ours);
        assert!(!types().iter().any(|t| t == TRANSIENT_TYPE));

        match saved {
            Some(text) => clipboard.set_text(&text, false).unwrap(),
            None => {
                NSPasteboard::generalPasteboard().clearContents();
            }
        }
    }

    #[test]
    fn the_change_count_is_readable() {
        let _ = DarwinClipboard.sequence_number();
    }
}
