//! The Windows platform: every Win32 call the resident process makes.
//!
//! `cadent/platform/win32.py`, ported against the same ADRs. Windows is the
//! Whole tier: a low-level keyboard hook that only watches, `SendInput` for
//! typing and for the paste chord, the Win32 clipboard with the history
//! exclusion format, and the executable name as app identity (ADR 0001,
//! ADR 0004).

pub mod autostart;
mod clipboard;
mod focus;
mod input;
mod overlay;
mod paint;
pub mod shell;
pub mod testing;

use super::{capabilities_for, Platform, Tier};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, ProcessPowerThrottling, SetProcessInformation, TerminateProcess,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// A null-terminated UTF-16 copy of `text`, as the `W` functions want it.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A handle that is closed when it goes out of scope.
pub(crate) struct Owned(pub HANDLE);

impl Owned {
    pub(crate) fn new(handle: HANDLE) -> Option<Owned> {
        (!handle.is_null()).then_some(Owned(handle))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

/// Opt this process out of EcoQoS, which Windows applies to a process it
/// takes for background work: on a hybrid CPU that moves its threads onto the
/// efficiency cores (PR #249, PR #250).
pub fn keep_full_speed() {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    let ok = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };
    if ok == 0 {
        crate::warn!(
            "platform: Windows refused the throttling opt-out: {}",
            std::io::Error::last_os_error()
        );
    }
}

/// Physical cores, counted from the processor-core records Windows keeps.
pub fn physical_cores() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut length = 0u32;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut length) };
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    let records = buffer.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, records, &mut length) } == 0 {
        return None;
    }
    let (mut offset, mut cores) = (0usize, 0usize);
    while offset < length as usize {
        let record = unsafe {
            &*((buffer.as_ptr() as *const u8).add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
        };
        if record.Size == 0 {
            break;
        }
        cores += 1;
        offset += record.Size as usize;
    }
    (cores > 0).then_some(cores)
}

pub fn terminate_process(pid: u32) {
    if let Some(process) = Owned::new(unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) }) {
        unsafe { TerminateProcess(process.0, 1) };
    }
}

pub fn create() -> Result<Platform, String> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    Ok(Platform {
        capabilities: capabilities_for(Tier::Whole, true, None),
        keyboard: Arc::new(input::Win32Keyboard::new()),
        clipboard: Arc::new(clipboard::Win32Clipboard),
        focused_app: Arc::new(focus::Win32FocusedApp),
        hotkey_tap: Arc::new(input::Win32HotkeyTap),
        pill: Some(Arc::new(shell::Win32Pill)),
        tray_ink_is_dark: shell::tray_ink() == shell::Ink::BLACK,
    })
}
