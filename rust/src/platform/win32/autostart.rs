//! Run at login, and the guard against a second copy.
//!
//! Today's app writes the value `Cadent` under the current user's `Run` key
//! and holds the mutex `Local\Cadent-single-instance`. While this is a
//! prototype that runs beside an installed Cadent, it uses names of its own
//! for both, so that neither app starts, stops or shuts out the other.

use super::{wide, Owned};
use crate::platform::Autostart;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::CreateMutexW;

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "Cadent (Rust prototype)";
const MUTEX_NAME: &str = "Local\\Cadent-rs-single-instance";

/// What Windows runs at login: this executable, and the data directory it is
/// using now when that was chosen through `CADENT_DATA_DIR`. A login has no
/// such variable, and without the argument a copy started on a scratch
/// directory would come back on the real one.
pub fn run_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    match std::env::var("CADENT_DATA_DIR") {
        Ok(dir) if !dir.is_empty() => format!("\"{}\" --data-dir \"{dir}\"", exe.display()),
        _ => format!("\"{}\"", exe.display()),
    }
}

pub struct RunKey {
    key_path: String,
    value: String,
}

impl RunKey {
    pub fn for_this_app() -> RunKey {
        RunKey::at(RUN_KEY, VALUE_NAME)
    }

    /// A key and value of the caller's choosing, which is how the tests keep
    /// away from the real `Run` key.
    pub fn at(key_path: &str, value: &str) -> RunKey {
        RunKey {
            key_path: key_path.to_string(),
            value: value.to_string(),
        }
    }

    pub fn command(&self) -> Option<String> {
        let mut buffer = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buffer) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(&self.key_path).as_ptr(),
                wide(&self.value).as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr() as *mut _,
                &mut size,
            )
        };
        if status != 0 {
            return None;
        }
        let units = (size as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buffer[..units]))
    }

    pub fn set_command(&self, command: Option<&str>) -> Result<(), String> {
        let mut key: HKEY = std::ptr::null_mut();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(&self.key_path).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        if status != 0 {
            return Err(format!("the Run key would not open (error {status})"));
        }
        let name = wide(&self.value);
        let status = match command {
            Some(command) => {
                let data = wide(command);
                unsafe {
                    RegSetValueExW(
                        key,
                        name.as_ptr(),
                        0,
                        REG_SZ,
                        data.as_ptr() as *const u8,
                        (data.len() * 2) as u32,
                    )
                }
            }
            None => match unsafe { RegDeleteValueW(key, name.as_ptr()) } {
                ERROR_FILE_NOT_FOUND => 0,
                other => other,
            },
        };
        unsafe { RegCloseKey(key) };
        if status != 0 {
            return Err(format!("the Run key would not take the change (error {status})"));
        }
        Ok(())
    }
}

impl Autostart for RunKey {
    fn is_enabled(&self) -> bool {
        self.command().is_some()
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        self.set_command(enabled.then(run_command).as_deref())
    }

    fn label(&self) -> &'static str {
        "Start with Windows"
    }
}

/// Take the named mutex. Windows lets go of it when the process ends, however
/// it ends.
pub fn claim_single_instance() -> bool {
    claim(MUTEX_NAME)
}

fn claim(name: &str) -> bool {
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) };
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    match Owned::new(handle) {
        Some(mutex) if !already => {
            std::mem::forget(mutex);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::RegDeleteTreeW;

    struct Throwaway(String);

    impl Throwaway {
        fn new(name: &str) -> Throwaway {
            Throwaway(format!(r"Software\Cadent-rs-test-{name}-{}", std::process::id()))
        }
    }

    impl Drop for Throwaway {
        fn drop(&mut self) {
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
        }
    }

    #[test]
    fn enabling_writes_the_value_and_disabling_removes_it() {
        let key = Throwaway::new("toggle");
        let run = RunKey::at(&format!(r"{}\Run", key.0), "Cadent (test)");
        assert!(!run.is_enabled());
        run.set_enabled(true).unwrap();
        assert!(run.is_enabled());
        let command = run.command().unwrap();
        assert!(
            command.starts_with('"') && command.to_lowercase().contains(".exe\""),
            "{command}"
        );
        run.set_enabled(false).unwrap();
        assert!(!run.is_enabled());
        run.set_enabled(false).unwrap();
    }

    #[test]
    fn one_value_never_touches_another_in_the_same_key() {
        let key = Throwaway::new("beside");
        let path = format!(r"{}\Run", key.0);
        let installed = RunKey::at(&path, "Cadent");
        installed
            .set_command(Some("\"C:\\Program Files\\Cadent\\Cadent.exe\""))
            .unwrap();
        let prototype = RunKey::at(&path, VALUE_NAME);
        prototype
            .set_command(Some("\"x.exe\" --data-dir \"C:\\scratch dir\""))
            .unwrap();
        assert_eq!(
            prototype.command().as_deref(),
            Some("\"x.exe\" --data-dir \"C:\\scratch dir\"")
        );
        prototype.set_enabled(false).unwrap();
        assert_eq!(
            installed.command().as_deref(),
            Some("\"C:\\Program Files\\Cadent\\Cadent.exe\"")
        );
        assert_ne!(VALUE_NAME, "Cadent");
    }

    #[test]
    fn the_second_claim_on_a_name_is_refused() {
        let name = format!("Local\\Cadent-rs-test-{}", std::process::id());
        assert!(claim(&name));
        assert!(!claim(&name));
        assert!(!MUTEX_NAME.eq_ignore_ascii_case("Local\\Cadent-single-instance"));
    }
}
