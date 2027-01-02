//! The focused app: its executable name, which is its identity on Windows
//! (ADR 0004), and whether it is elevated beyond this process's reach.

use super::Owned;
use crate::platform::FocusedApp;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, HANDLE, HWND};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub const UNKNOWN_APP: &str = "unknown";
const BLOCKED: &str = "focused window is elevated (admin)";

pub(crate) fn process_of(window: HWND) -> Option<u32> {
    if window.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    (pid != 0).then_some(pid)
}

/// The file name of a process's executable, as Task Manager shows it.
pub(crate) fn executable_name(pid: u32) -> Option<String> {
    let process = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    path.rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Whether a process runs elevated. `None` when Windows will not say.
fn elevated(process: HANDLE) -> Option<bool> {
    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let token = Owned::new(token)?;
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut size = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    };
    (ok != 0).then_some(elevation.TokenIsElevated != 0)
}

pub struct Win32FocusedApp;

impl FocusedApp for Win32FocusedApp {
    fn name(&self) -> String {
        process_of(unsafe { GetForegroundWindow() })
            .and_then(executable_name)
            .unwrap_or_else(|| UNKNOWN_APP.to_string())
    }

    fn permission_granted(&self) -> bool {
        true
    }

    /// An elevated window drops `SendInput` and a synthetic paste chord alike,
    /// and reports success for both, so the only honest answer is not to try.
    /// A check that cannot be made never blocks.
    fn injection_blocked(&self) -> Option<String> {
        if unsafe { IsUserAnAdmin() } != 0 {
            return None;
        }
        let pid = process_of(unsafe { GetForegroundWindow() })?;
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        let Some(process) = Owned::new(process) else {
            return (unsafe { GetLastError() } == ERROR_ACCESS_DENIED).then(|| BLOCKED.to_string());
        };
        match elevated(process.0) {
            Some(false) => None,
            Some(true) | None => Some(BLOCKED.to_string()),
        }
    }

    fn running_apps(&self) -> Vec<(String, String)> {
        running_executables()
            .into_iter()
            .map(|name| (name.clone(), name.to_lowercase()))
            .collect()
    }
}

/// The executable name of every process, each once, in name order. Windows
/// has no list of "apps", so this is what today's "Add app" box offers too.
pub fn running_executables() -> Vec<String> {
    let Some(snapshot) = Owned::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut names = std::collections::BTreeMap::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
        if name.to_lowercase().ends_with(".exe") {
            names.entry(name.to_lowercase()).or_insert(name);
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    names.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_has_a_name_and_no_window_has_none() {
        let name = executable_name(std::process::id()).expect("this process can be named");
        assert!(name.to_lowercase().ends_with(".exe"), "{name}");
        assert!(!name.contains('\\'));
        assert_eq!(process_of(std::ptr::null_mut()), None);
    }

    #[test]
    fn this_process_knows_whether_it_is_elevated() {
        let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() };
        assert_eq!(elevated(me), Some(unsafe { IsUserAnAdmin() } != 0));
    }

    #[test]
    fn the_running_executables_are_named_once_each_and_include_this_one() {
        let names = running_executables();
        let me = std::env::current_exe().unwrap();
        let me = me.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(names.iter().any(|name| name.to_lowercase() == me), "{me}");
        let mut lowered: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
        let listed = lowered.len();
        lowered.dedup();
        assert_eq!(lowered.len(), listed);
    }
}
