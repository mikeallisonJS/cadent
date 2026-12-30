//! The one runtime behind the seam today: `transcribe.cpp`. This is the only
//! file that names it.

use super::{Landed, Rung, SAMPLE_RATE};
use std::path::Path;
use std::sync::Once;
use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, Session, SessionOptions};

/// ggml's Vulkan backend grows without bound on its defaults; see PR #249.
const COOPMAT2_SWITCH: &str = "GGML_VK_DISABLE_COOPMAT2";

static INIT: Once = Once::new();

/// Set a variable where the engine's `getenv` will find it.
#[cfg(not(windows))]
pub(crate) fn set_for_engine(name: &str, value: &str) {
    std::env::set_var(name, value);
}

/// On Windows the C runtime answers `getenv` from its own copy of the
/// environment, made when the process started. `std::env::set_var` changes
/// the process's environment and leaves that copy as it was, so the engine
/// would never see the switch; `_putenv_s` changes both.
#[cfg(windows)]
pub(crate) fn set_for_engine(name: &str, value: &str) {
    extern "C" {
        fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> std::ffi::c_int;
    }
    let (Ok(name), Ok(value)) = (std::ffi::CString::new(name), std::ffi::CString::new(value)) else {
        return;
    };
    if unsafe { _putenv_s(name.as_ptr(), value.as_ptr()) } != 0 {
        crate::warn!("speech: could not set {name:?} for the engine");
    }
}

fn init_backends() {
    INIT.call_once(|| {
        if std::env::var_os(COOPMAT2_SWITCH).is_none() {
            set_for_engine(COOPMAT2_SWITCH, "1");
        }
        if std::env::var_os("CADENT_ENGINE_LOG").is_none() {
            transcribe_cpp::disable_logging();
        }
        if let Err(err) = transcribe_cpp::init_backends_default() {
            crate::warn!("speech backends did not initialise: {err}");
        }
    });
}

fn backend_for(rung: Rung) -> Backend {
    match rung {
        Rung::Cpu => Backend::Cpu,
        Rung::Gpu if cfg!(target_os = "macos") => Backend::Metal,
        Rung::Gpu => Backend::Vulkan,
    }
}

#[derive(Default)]
pub struct Runtime {
    loaded: Option<(Session, Model)>,
}

impl Runtime {
    pub fn load(&mut self, path: &Path, rung: Rung, threads: u32) -> Result<Landed, String> {
        init_backends();
        self.close();
        let options = ModelOptions {
            backend: backend_for(rung),
            ..Default::default()
        };
        let model = Model::load_with(path, &options).map_err(|e| e.to_string())?;
        let session = model
            .session_with(&SessionOptions {
                n_threads: threads as i32,
                ..Default::default()
            })
            .map_err(|e| e.to_string())?;
        let device = model.device().map_err(|e| e.to_string())?;
        let landed = Landed {
            backend: model.backend(),
            device: device.description,
        };
        self.loaded = Some((session, model));
        Ok(landed)
    }

    /// Transcribe silences of these lengths: the real encode that proves a
    /// device, and what pays for a GPU's shaders.
    pub fn warm_up(&mut self, seconds: &[u32]) -> Result<(), String> {
        for s in seconds {
            self.run(&vec![0.0; (*s * SAMPLE_RATE) as usize], &[])?;
        }
        Ok(())
    }

    pub fn run(&mut self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        let (session, _) = self.loaded.as_mut().ok_or("no model is loaded")?;
        let options = RunOptions {
            language: Some("en".into()),
            vocabulary: vocabulary.to_vec(),
            ..Default::default()
        };
        let transcript = session.run(pcm, &options).map_err(|e| e.to_string())?;
        Ok(transcript.text.trim().to_string())
    }

    pub fn close(&mut self) {
        self.loaded = None;
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::set_for_engine;

    #[test]
    fn the_c_runtime_sees_a_switch_set_for_the_engine() {
        let name = c"CADENT_TEST_SWITCH_FOR_THE_ENGINE";
        assert!(unsafe { libc::getenv(name.as_ptr()) }.is_null());
        std::env::set_var("CADENT_TEST_SWITCH_SET_BY_RUST", "1");
        assert!(
            unsafe { libc::getenv(c"CADENT_TEST_SWITCH_SET_BY_RUST".as_ptr()) }.is_null(),
            "the C runtime now follows std::env::set_var; set_for_engine can go"
        );
        set_for_engine("CADENT_TEST_SWITCH_FOR_THE_ENGINE", "1");
        let seen = unsafe { libc::getenv(name.as_ptr()) };
        assert!(!seen.is_null());
        assert_eq!(unsafe { std::ffi::CStr::from_ptr(seen) }.to_bytes(), b"1");
        assert_eq!(
            std::env::var("CADENT_TEST_SWITCH_FOR_THE_ENGINE").as_deref(),
            Ok("1")
        );
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::set_for_engine;

    #[test]
    fn the_c_library_sees_a_switch_set_for_the_engine() {
        let name = c"CADENT_TEST_SWITCH_FOR_THE_ENGINE";
        assert!(unsafe { libc::getenv(name.as_ptr()) }.is_null());
        set_for_engine("CADENT_TEST_SWITCH_FOR_THE_ENGINE", "1");
        let seen = unsafe { libc::getenv(name.as_ptr()) };
        assert!(!seen.is_null());
        assert_eq!(unsafe { std::ffi::CStr::from_ptr(seen) }.to_bytes(), b"1");
    }
}
