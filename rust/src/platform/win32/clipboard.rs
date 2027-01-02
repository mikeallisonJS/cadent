//! The Win32 clipboard: text in and out, the history exclusion format, and
//! the sequence number that says whether someone else has written since.

use super::wide;
use crate::platform::Clipboard;
use std::time::Duration;
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
const EXCLUDE_FORMAT_NAME: &str = "ExcludeClipboardContentFromMonitorProcessing";
const OPEN_ATTEMPTS: u32 = 10;
const OPEN_RETRY: Duration = Duration::from_millis(50);

/// The clipboard, held open until this is dropped. Another program may have
/// it open, so opening is retried for half a second.
struct Open;

impl Open {
    fn new() -> Result<Open, String> {
        for _ in 0..OPEN_ATTEMPTS {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Ok(Open);
            }
            std::thread::sleep(OPEN_RETRY);
        }
        Err("could not open the clipboard".into())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// Hand `bytes` to the clipboard under `format`. The clipboard owns the
/// memory once it accepts it.
unsafe fn put(format: u32, bytes: &[u8]) -> Result<(), String> {
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if handle.is_null() {
        return Err("GlobalAlloc failed".into());
    }
    let target = GlobalLock(handle) as *mut u8;
    if target.is_null() {
        GlobalFree(handle);
        return Err("GlobalLock failed".into());
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
    GlobalUnlock(handle);
    if SetClipboardData(format, handle as HANDLE).is_null() {
        let error = std::io::Error::last_os_error();
        GlobalFree(handle);
        return Err(format!("SetClipboardData failed: {error}"));
    }
    Ok(())
}

pub struct Win32Clipboard;

impl Clipboard for Win32Clipboard {
    fn get_text(&self) -> Option<String> {
        let _open = Open::new().ok()?;
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return None;
            }
            let text = GlobalLock(handle) as *const u16;
            if text.is_null() {
                return None;
            }
            let mut length = 0;
            while *text.add(length) != 0 {
                length += 1;
            }
            let copy = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            GlobalUnlock(handle);
            Some(copy)
        }
    }

    fn set_text(&self, text: &str, exclude_from_history: bool) -> Result<(), String> {
        let _open = Open::new()?;
        let units = wide(text);
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        unsafe {
            EmptyClipboard();
            put(CF_UNICODETEXT, &bytes)?;
            if exclude_from_history {
                let format = RegisterClipboardFormatW(wide(EXCLUDE_FORMAT_NAME).as_ptr());
                if format != 0 {
                    let _ = put(format, &0u32.to_le_bytes());
                }
            }
        }
        Ok(())
    }

    fn sequence_number(&self) -> u64 {
        unsafe { GetClipboardSequenceNumber() as u64 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::DataExchange::CountClipboardFormats;

    fn excluded_from_history() -> bool {
        let _open = Open::new().expect("the clipboard opens");
        unsafe {
            let format = RegisterClipboardFormatW(wide(EXCLUDE_FORMAT_NAME).as_ptr());
            format != 0 && IsClipboardFormatAvailable(format) != 0
        }
    }

    /// Writes the real clipboard, so it runs only when asked for by name, and
    /// puts back what was there. A clipboard holding something other than
    /// text is left alone, because text is all this could put back.
    #[test]
    #[ignore = "writes the real clipboard"]
    fn text_survives_the_clipboard_with_and_without_the_exclusion_format() {
        let clipboard = Win32Clipboard;
        let saved = clipboard.get_text();
        if saved.is_none() && unsafe { CountClipboardFormats() } != 0 {
            eprintln!("skipped: the clipboard holds something that is not text");
            return;
        }
        let before = clipboard.sequence_number();
        let text = "Cadent ✓ 日本語 😀";
        clipboard.set_text(text, true).unwrap();
        let hidden = (clipboard.get_text(), excluded_from_history());
        let after_first = clipboard.sequence_number();
        clipboard.set_text(text, false).unwrap();
        let plain = (clipboard.get_text(), excluded_from_history());
        match &saved {
            Some(original) => clipboard.set_text(original, false).unwrap(),
            None => unsafe {
                let _open = Open::new().unwrap();
                EmptyClipboard();
            },
        }
        assert_eq!(hidden, (Some(text.to_string()), true));
        assert_eq!(plain, (Some(text.to_string()), false));
        assert!(after_first > before);
        assert_eq!(clipboard.get_text(), saved);
    }
}
