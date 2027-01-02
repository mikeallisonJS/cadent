//! What every pane and page works with: the config and where it lives, the
//! platform's facts, what the resident process last said, and the few things
//! a window does that reach outside itself.

use cadent::config::{Config, Issue};
use cadent::facts::{Facts, Session};
use cadent::link::{Standing, ToResident};
use cadent::platform::Tier;
use cadent::store::ConfigStore;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The things a window does that are not its own drawing: talk to the
/// resident process, show a file, ask for one, copy, close. A test fills
/// this with a recorder.
pub trait Shell {
    fn tell(&mut self, message: ToResident);
    fn open_path(&mut self, path: &Path);
    fn choose_file(&mut self, start: &Path) -> Option<PathBuf>;
    fn copy(&mut self, text: &str);
    fn close(&mut self);
    /// Show the folder of licence texts that ships beside the program.
    fn open_licences(&mut self) {}
}

/// What the machine is, as far as a recommendation needs to know.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Machine {
    pub ram_gb: Option<f64>,
    pub physical_cores: usize,
    pub metal_gpu: bool,
    /// Width over height of the screen's work area, for the overlay map.
    pub work_area_aspect: f64,
}

pub struct Ctx {
    pub data_dir: PathBuf,
    pub facts: Facts,
    pub session: Session,
    pub config: Config,
    /// What `config.json` holds now, when somebody has edited it since it
    /// was last read. Cadent is still running on `config`.
    pub on_disk: Option<Config>,
    /// Values the file holds that could not be used.
    pub issues: Vec<Issue>,
    /// False when `config.json` is there and is not a JSON object.
    pub readable: bool,
    pub standing: Standing,
    /// Whether a resident process is on the other end.
    pub linked: bool,
    pub devices: Vec<String>,
    pub machine: Machine,
    pub high_contrast: bool,
    pub shell: Box<dyn Shell>,
}

impl Ctx {
    pub fn config_path(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    pub fn vocab_path(&self) -> PathBuf {
        self.data_dir.join("vocabulary.json")
    }

    pub fn snippets_path(&self) -> PathBuf {
        self.data_dir.join("snippets.json")
    }

    pub fn history_path(&self) -> PathBuf {
        self.data_dir.join("history.db")
    }

    pub fn llm_dir(&self) -> PathBuf {
        self.data_dir.join("models").join("llm")
    }

    /// What a config with no injection method of its own falls back to here.
    pub fn default_strategy(&self) -> &'static str {
        if self.session.tier == Tier::Whole || !self.session.paste_available {
            "type"
        } else {
            "clipboard"
        }
    }

    /// Read `config.json` again.
    pub fn reload(&mut self) {
        let (store, config) = ConfigStore::open(&self.config_path(), self.default_strategy());
        self.readable = store.readable;
        self.config = config;
        self.on_disk = None;
        self.issues = cadent::store::read_raw(&self.config_path())
            .map(|raw| cadent::config::issues(&Value::Object(raw), self.default_strategy()))
            .unwrap_or_default();
    }

    /// Look at the file without taking it up: an edit made outside Cadent is
    /// shown, and applies when Cadent next reads the file.
    pub fn peek(&mut self) {
        let Some(raw) = cadent::store::read_raw(&self.config_path()) else {
            return;
        };
        let raw = Value::Object(raw);
        let on_disk = cadent::config::parse(&raw);
        self.issues = cadent::config::issues(&raw, self.default_strategy());
        self.on_disk = (!cadent::config::differences(&self.config, &on_disk).is_empty()).then_some(on_disk);
    }

    /// The fields somebody changed in the file outside Cadent, with the
    /// value each has there.
    pub fn divergence(&self) -> Vec<(String, String)> {
        self.on_disk
            .as_ref()
            .map(|on_disk| cadent::config::differences(&self.config, on_disk))
            .unwrap_or_default()
    }

    /// Write these fields and nothing else, read the file back, and tell the
    /// resident process. Instant apply: there is no draft and no OK.
    pub fn set(&mut self, delta: &[(&str, Value)]) {
        let (mut store, _) = ConfigStore::open(&self.config_path(), self.default_strategy());
        store.set(delta);
        self.reload();
        self.shell.tell(ToResident::Changed);
    }

    /// The speech model files this config asks for, and whether any is there.
    pub fn speech_files(&self) -> Vec<PathBuf> {
        cadent::models::speech_plan(&self.config, &self.data_dir, self.machine.physical_cores)
            .files()
            .into_iter()
            .map(Path::to_path_buf)
            .collect()
    }

    pub fn speech_model_downloaded(&self) -> bool {
        self.speech_files().iter().all(|file| file.is_file())
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use cadent::facts::{self, Os};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, Default)]
    pub struct Log {
        pub told: Vec<ToResident>,
        pub opened: Vec<PathBuf>,
        pub copied: Vec<String>,
        pub closed: bool,
        /// What the file dialog answers.
        pub file: Option<PathBuf>,
    }

    pub struct Recorder(pub Rc<RefCell<Log>>);

    impl Shell for Recorder {
        fn tell(&mut self, message: ToResident) {
            self.0.borrow_mut().told.push(message);
        }
        fn open_path(&mut self, path: &Path) {
            self.0.borrow_mut().opened.push(path.to_path_buf());
        }
        fn choose_file(&mut self, _start: &Path) -> Option<PathBuf> {
            self.0.borrow().file.clone()
        }
        fn copy(&mut self, text: &str) {
            self.0.borrow_mut().copied.push(text.to_string());
        }
        fn close(&mut self) {
            self.0.borrow_mut().closed = true;
        }
    }

    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cadent-ui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A context on a scratch data directory, on the OS asked for. The rules
    /// in its config are the ones that OS ships, whatever machine the test
    /// runs on.
    pub fn ctx_on(name: &str, os: Os, session: Session) -> (Ctx, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        let data_dir = scratch(name);
        let mut ctx = Ctx {
            data_dir,
            facts: facts::facts(os, &session),
            session,
            config: Config::default(),
            on_disk: None,
            issues: Vec::new(),
            readable: true,
            standing: Standing {
                speech_ready: true,
                downloading: None,
                permission_granted: true,
                autostart: false,
            },
            linked: true,
            devices: vec!["Headset".into(), "Webcam".into()],
            machine: Machine {
                ram_gb: Some(32.0),
                physical_cores: 8,
                metal_gpu: false,
                work_area_aspect: 1.78,
            },
            high_contrast: false,
            shell: Box::new(Recorder(log.clone())),
        };
        ctx.reload();
        let shipped: Vec<Value> = if os == Os::Windows {
            cadent::config::windows_default_overrides()
        } else {
            Vec::new()
        }
        .iter()
        .map(cadent::config::AppOverride::to_raw)
        .collect();
        let (mut store, _) = ConfigStore::open(&ctx.config_path(), ctx.default_strategy());
        store.set(&[("app_overrides", Value::Array(shipped))]);
        ctx.reload();
        (ctx, log)
    }

    pub fn ctx(name: &str) -> (Ctx, Rc<RefCell<Log>>) {
        ctx_on(name, Os::Windows, Session::whole())
    }

    pub fn raw_config(ctx: &Ctx) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(ctx.config_path()).unwrap()).unwrap()
    }
}
