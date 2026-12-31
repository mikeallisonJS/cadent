//! The Vulkan loader, asked for only when it is used.
//!
//! The speech worker is linked against `vulkan-1.dll`, which graphics drivers
//! install. Linked the ordinary way, Windows refuses to start the worker on a
//! PC that has none, the CPU rung included. So the worker is linked to load
//! it on first use (`/DELAYLOAD`, in `build.rs`), and this is what answers
//! when that load fails: every Vulkan function is stood in for by one that
//! says Vulkan could not be initialised. The engine then finds no Vulkan
//! device, the GPU rung fails as it would with a driver that does not work,
//! and the ladder goes on to the CPU.
//!
//! `CADENT_TEST_NO_VULKAN` makes the load fail on a PC that has the loader,
//! which is the only way to see this path on one.

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};

const LOADER: &str = "vulkan-1.dll";
const VK_ERROR_INITIALIZATION_FAILED: i32 = -3;

const NOTE_PRE_LOAD_LIBRARY: u32 = 1;
const NOTE_PRE_GET_PROC_ADDRESS: u32 = 2;
const FAIL_LOAD_LIBRARY: u32 = 3;
const FAIL_GET_PROC: u32 = 4;

/// `DelayLoadProc` in `delayimp.h`.
#[repr(C)]
pub struct Procedure {
    by_name: i32,
    name: *const c_char,
}

/// `DelayLoadInfo` in `delayimp.h`.
#[repr(C)]
pub struct Info {
    size: u32,
    descriptor: *const c_void,
    slot: *mut *const c_void,
    dll: *const c_char,
    procedure: Procedure,
    module: *mut c_void,
    current: *const c_void,
    last_error: u32,
}

static MISSING: AtomicBool = AtomicBool::new(false);

/// Whether the Vulkan loader was asked for and was not there.
pub fn vulkan_missing() -> bool {
    MISSING.load(Ordering::Relaxed)
}

/// Stands in for any Vulkan function that answers with a result.
unsafe extern "system" fn not_initialised() -> i32 {
    VK_ERROR_INITIALIZATION_FAILED
}

/// Stands in for the two that answer with a function: there is none.
unsafe extern "system" fn no_function() -> *const c_void {
    std::ptr::null()
}

fn is_loader(info: &Info) -> bool {
    !info.dll.is_null()
        && unsafe { CStr::from_ptr(info.dll) }
            .to_str()
            .is_ok_and(|name| name.eq_ignore_ascii_case(LOADER))
}

/// What a missing function is stood in for by, from its name.
pub fn stand_in(name: &str) -> *const c_void {
    if name.ends_with("ProcAddr") {
        no_function as *const c_void
    } else {
        not_initialised as *const c_void
    }
}

fn stand_in_for(info: &Info) -> *const c_void {
    let name = if info.procedure.by_name != 0 && !info.procedure.name.is_null() {
        unsafe { CStr::from_ptr(info.procedure.name) }
            .to_str()
            .unwrap_or("")
    } else {
        ""
    };
    stand_in(name)
}

/// A module handle that is certainly valid and certainly has no Vulkan
/// function in it: this executable's own.
fn this_module() -> *const c_void {
    unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as *const c_void }
}

/// The linker's helper calls this when the loader or one of its functions
/// cannot be found.
///
/// # Safety
/// Called by the delay-load helper with a valid `DelayLoadInfo`.
pub unsafe extern "system" fn on_failure(notification: u32, info: *mut Info) -> *const c_void {
    let Some(info) = info.as_ref() else {
        return std::ptr::null();
    };
    if !is_loader(info) {
        return std::ptr::null();
    }
    match notification {
        FAIL_LOAD_LIBRARY => {
            MISSING.store(true, Ordering::Relaxed);
            this_module()
        }
        FAIL_GET_PROC => stand_in_for(info),
        _ => std::ptr::null(),
    }
}

/// The helper calls this before each step. It does nothing unless the test
/// switch is set, when it answers as a PC with no loader would.
///
/// # Safety
/// Called by the delay-load helper with a valid `DelayLoadInfo`.
pub unsafe extern "system" fn on_notice(notification: u32, info: *mut Info) -> *const c_void {
    let Some(info) = info.as_ref() else {
        return std::ptr::null();
    };
    if !is_loader(info) || std::env::var_os("CADENT_TEST_NO_VULKAN").is_none() {
        return std::ptr::null();
    }
    match notification {
        NOTE_PRE_LOAD_LIBRARY => {
            MISSING.store(true, Ordering::Relaxed);
            this_module()
        }
        NOTE_PRE_GET_PROC_ADDRESS => stand_in_for(info),
        _ => std::ptr::null(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_function_says_vulkan_could_not_be_initialised() {
        let create: unsafe extern "system" fn() -> i32 =
            unsafe { std::mem::transmute(stand_in("vkCreateInstance")) };
        assert_eq!(unsafe { create() }, VK_ERROR_INITIALIZATION_FAILED);
        let lookup: unsafe extern "system" fn() -> *const c_void =
            unsafe { std::mem::transmute(stand_in("vkGetInstanceProcAddr")) };
        assert!(unsafe { lookup() }.is_null());
        assert!(unsafe {
            std::mem::transmute::<_, unsafe extern "system" fn() -> *const c_void>(stand_in(
                "vkGetDeviceProcAddr",
            ))()
        }
        .is_null());
    }

    #[test]
    fn only_the_vulkan_loader_is_answered_for() {
        let other = c"some-other.dll";
        let name = c"vkCreateInstance";
        let mut info = Info {
            size: std::mem::size_of::<Info>() as u32,
            descriptor: std::ptr::null(),
            slot: std::ptr::null_mut(),
            dll: other.as_ptr(),
            procedure: Procedure {
                by_name: 1,
                name: name.as_ptr(),
            },
            module: std::ptr::null_mut(),
            current: std::ptr::null(),
            last_error: 126,
        };
        assert!(unsafe { on_failure(FAIL_LOAD_LIBRARY, &mut info) }.is_null());
        assert!(unsafe { on_failure(FAIL_GET_PROC, &mut info) }.is_null());
        let loader = c"VULKAN-1.dll";
        info.dll = loader.as_ptr();
        assert!(!unsafe { on_failure(FAIL_LOAD_LIBRARY, &mut info) }.is_null());
        assert_eq!(
            unsafe { on_failure(FAIL_GET_PROC, &mut info) },
            not_initialised as *const c_void
        );
        assert!(vulkan_missing());
    }
}
