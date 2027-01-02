//! The Windows platform: every Win32 call the resident process makes.
//!
//! `cadent/platform/win32.py`, ported against the same ADRs. Windows is the
//! Whole tier: a low-level keyboard hook that only watches, `SendInput` for
//! typing and for the paste chord, the Win32 clipboard with the history
//! exclusion format, and the executable name as app identity (ADR 0001,
//! ADR 0004).

pub mod autostart;
mod clipboard;
pub mod delayload;
mod focus;
mod input;
pub mod microphone;
mod overlay;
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

fn full_speed_for(process: HANDLE) -> bool {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    unsafe {
        SetProcessInformation(
            process,
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        ) != 0
    }
}

/// Put a child in a job that Windows ends when its last handle closes, which
/// it does when this process ends however it ends, and opt the child out of
/// EcoQoS from outside.
pub fn adopt_child(child: &std::process::Child) -> Option<Box<dyn std::any::Any + Send>> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    let process = child.as_raw_handle() as HANDLE;
    if !full_speed_for(process) {
        crate::warn!(
            "platform: Windows refused the throttling opt-out for a child: {}",
            std::io::Error::last_os_error()
        );
    }
    let job = Owned::new(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let tied = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) != 0
            && AssignProcessToJobObject(job.0, process) != 0
    };
    if !tied {
        crate::warn!(
            "platform: a child could not be tied to this process: {}",
            std::io::Error::last_os_error()
        );
        return None;
    }
    Some(Box::new(job))
}

pub fn terminate_process(pid: u32) {
    if let Some(process) = Owned::new(unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) }) {
        unsafe { TerminateProcess(process.0, 1) };
    }
}

pub fn create() -> Result<Platform, String> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if let Some(id) = crate::config::APP_USER_MODEL_ID {
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(wide(id).as_ptr()) };
    }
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

#[cfg(test)]
mod full_speed_tests {
    use super::*;
    use windows_sys::Win32::System::Threading::GetProcessInformation;

    #[test]
    fn windows_is_told_to_run_this_process_at_full_speed_and_says_it_was() {
        keep_full_speed();
        let mut state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: 0,
            StateMask: 0,
        };
        let read = unsafe {
            GetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                &mut state as *mut _ as *mut _,
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        };
        assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
        assert_ne!(state.ControlMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED, 0);
        assert_eq!(state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED, 0);
    }
}
