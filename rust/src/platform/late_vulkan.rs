//! The Vulkan loader, asked for only when it is used: what
//! `win32/delayload.rs` does for Windows, done for Linux.
//!
//! The engine names four Vulkan functions outright and finds every other
//! one through the first of them. Linked the ordinary way, that puts
//! `libvulkan.so.1` among the libraries the speech worker needs, and a
//! machine without it cannot start the worker at all, the CPU rung included.
//! ELF has no way to load a needed library late, so the worker defines those
//! four itself (`src/bin/cadent-speech.rs`) and each asks here. The linker
//! then has nothing left to take from the loader and leaves it out.
//!
//! Where the loader is there, the four are its own, found the first time the
//! engine calls one. Where it is not, they answer as the Windows stand-ins
//! do: the two that look a function up find none, so the engine sees no
//! Vulkan, the GPU rung fails as it would with no driver, and the ladder
//! goes on to the CPU.
//!
//! `CADENT_TEST_NO_VULKAN` makes the loader count as missing on a machine
//! that has it, as on Windows.

use std::ffi::{c_char, c_void, CStr};
use std::sync::OnceLock;

pub const LOADER: &CStr = c"libvulkan.so.1";
pub const TEST_SWITCH: &str = "CADENT_TEST_NO_VULKAN";

/// `PFN_vkVoidFunction`: a function of some other shape, or none.
pub type AnyFunction = Option<unsafe extern "C" fn()>;
pub type Lookup = unsafe extern "C" fn(*mut c_void, *const c_char) -> AnyFunction;
/// `vkGetPhysicalDeviceFeatures2(physicalDevice, pFeatures)`.
pub type Features = unsafe extern "C" fn(*mut c_void, *mut c_void);
/// `vkCmdCopyBuffer(commandBuffer, srcBuffer, dstBuffer, regionCount,
/// pRegions)`. A buffer is a 64-bit handle that is not a pointer.
pub type CopyBuffer = unsafe extern "C" fn(*mut c_void, u64, u64, u32, *const c_void);

/// The loader's own four.
pub struct Loader {
    pub get_instance_proc_addr: Lookup,
    pub get_device_proc_addr: Lookup,
    pub get_physical_device_features2: Features,
    pub cmd_copy_buffer: CopyBuffer,
}

impl Loader {
    /// Load `library` and find the four in it. `None` where it is not on
    /// this machine, or is not a Vulkan loader. It is never unloaded.
    pub fn open(library: &CStr) -> Option<Loader> {
        let handle = unsafe { libc::dlopen(library.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            return None;
        }
        let find = |name: &CStr| {
            let found = unsafe { libc::dlsym(handle, name.as_ptr()) };
            (!found.is_null()).then_some(found)
        };
        unsafe {
            Some(Loader {
                get_instance_proc_addr: std::mem::transmute::<*mut c_void, Lookup>(find(
                    c"vkGetInstanceProcAddr",
                )?),
                get_device_proc_addr: std::mem::transmute::<*mut c_void, Lookup>(find(
                    c"vkGetDeviceProcAddr",
                )?),
                get_physical_device_features2: std::mem::transmute::<*mut c_void, Features>(find(
                    c"vkGetPhysicalDeviceFeatures2",
                )?),
                cmd_copy_buffer: std::mem::transmute::<*mut c_void, CopyBuffer>(find(c"vkCmdCopyBuffer")?),
            })
        }
    }
}

static LOADED: OnceLock<Option<Loader>> = OnceLock::new();

/// The loader, asked for the first time this is called.
pub fn loader() -> Option<&'static Loader> {
    LOADED
        .get_or_init(|| {
            if std::env::var_os(TEST_SWITCH).is_some() {
                crate::info!("speech: {TEST_SWITCH} is set, so the Vulkan loader counts as missing");
                return None;
            }
            let found = Loader::open(LOADER);
            if found.is_none() {
                crate::info!(
                    "speech: no Vulkan loader ({}) on this machine; only the CPU can be tried",
                    LOADER.to_string_lossy()
                );
            }
            found
        })
        .as_ref()
}

/// Whether the Vulkan loader was asked for and was not there.
pub fn vulkan_missing() -> bool {
    matches!(LOADED.get(), Some(None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_that_is_not_there_gives_no_loader() {
        assert!(Loader::open(c"libvulkan-of-no-machine.so.1").is_none());
    }

    #[test]
    fn a_library_that_is_no_vulkan_loader_gives_none_either() {
        assert!(Loader::open(c"libc.so.6").is_none());
    }

    #[test]
    fn the_switch_makes_the_loader_count_as_missing() {
        std::env::set_var(TEST_SWITCH, "1");
        assert!(loader().is_none());
        assert!(vulkan_missing());
    }
}
