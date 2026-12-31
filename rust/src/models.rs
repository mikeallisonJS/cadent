//! The models Cadent can download, and which one a machine gets.
//!
//! Speech has three rows. Two are from `docs/research/transcribe-cpp-engine.md`
//! §7: Parakeet v2 at Q4_K_M is the default, and the 110M Parakeet is the fast
//! row and the default where the CPU is slow and no GPU works. The third is
//! today's multilingual row, Parakeet v3, which hears 25 languages and is
//! loaded only when somebody picks it. Cleanup keeps
//! today's four rows. Every file names the commit it comes from, its size and
//! its SHA-256, so a download can be resumed and then checked.

use crate::config::Config;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub file: &'static str,
    pub repo: &'static str,
    pub revision: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    /// A model that thinks unless its prompt tells it not to.
    pub no_think: bool,
}

impl ModelFile {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file
        )
    }
}

pub const SPEECH_DEFAULT: ModelFile = ModelFile {
    file: "parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
    repo: "handy-computer/parakeet-tdt-0.6b-v2-gguf",
    revision: "58239cf6d0ecb0af921e7936c1e5e0a8dba91dbb",
    sha256: "4853f9653f641d376e6f7de65d73c7a34a73677704a606727bf51acc83f999f3",
    size: 475_491_840,
    no_think: false,
};

pub const SPEECH_FAST: ModelFile = ModelFile {
    file: "parakeet-tdt_ctc-110m-Q8_0.gguf",
    repo: "handy-computer/parakeet-tdt_ctc-110m-gguf",
    revision: "1c3f0d5378fdd358905cc410a93ed9e64f52d170",
    sha256: "7dd44c74a331d788a4e5f8b16913b3feb29ced22cf5613aad0e0f6cd30516296",
    size: 135_373_280,
    no_think: false,
};

pub const SPEECH_MULTILINGUAL: ModelFile = ModelFile {
    file: "parakeet-tdt-0.6b-v3-Q4_K_M.gguf",
    repo: "handy-computer/parakeet-tdt-0.6b-v3-gguf",
    revision: "d8d8c32cb2017c57e5307767343e97870f8a7f53",
    sha256: "b68557be1e3c40207fd7c4bd9d63f1d3316b963f15325bfb0cc16a8bb0ffd181",
    size: 485_425_504,
    no_think: false,
};

pub const SPEECH: [&ModelFile; 3] = [&SPEECH_DEFAULT, &SPEECH_FAST, &SPEECH_MULTILINGUAL];

pub const CLEANUP: [ModelFile; 4] = [
    ModelFile {
        file: "Llama-3.2-1B-Instruct-Q4_K_M.gguf",
        repo: "bartowski/Llama-3.2-1B-Instruct-GGUF",
        revision: "067b946cf014b7c697f3654f621d577a3e3afd1c",
        sha256: "6f85a640a97cf2bf5b8e764087b1e83da0fdb51d7c9fab7d0fece9385611df83",
        size: 807_694_464,
        no_think: false,
    },
    ModelFile {
        file: "Qwen3-1.7B-Q4_K_M.gguf",
        repo: "unsloth/Qwen3-1.7B-GGUF",
        revision: "d7f544eead698dbd1f15126ef60b45a1e1933222",
        sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
        size: 1_107_409_472,
        no_think: true,
    },
    ModelFile {
        file: "Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        repo: "bartowski/Llama-3.2-3B-Instruct-GGUF",
        revision: "5ab33fa94d1d04e903623ae72c95d1696f09f9e8",
        sha256: "6c1a2b41161032677be168d354123594c0e6e67d2b9227c84f296ad037c728ff",
        size: 2_019_377_696,
        no_think: false,
    },
    ModelFile {
        file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        repo: "unsloth/Qwen3-4B-Instruct-2507-GGUF",
        revision: "a06e946bb6b655725eafa393f4a9745d460374c9",
        sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
        size: 2_497_281_120,
        no_think: false,
    },
];

pub const SPEECH_SUBDIR: &str = "models/transcribe-cpp";

/// Fewer physical cores than this is a slow CPU. It is the line today's app
/// draws before it recommends Parakeet on a CPU; nothing between a 2018
/// four-core and a 2023 flagship has been measured to place it better.
pub const SLOW_CPU_CORES: usize = 4;

/// The row a file name belongs to, or `None` for a file the user brought.
pub fn known(path: &Path) -> Option<&'static ModelFile> {
    let name = path.file_name()?.to_str()?;
    SPEECH.into_iter().chain(CLEANUP.iter()).find(|m| m.file == name)
}

/// Which speech files a config asks for on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechPlan {
    /// What loads on the GPU, and on the CPU unless `on_slow_cpu` says otherwise.
    pub model: PathBuf,
    /// What loads on the CPU rung instead, on a slow CPU.
    pub on_slow_cpu: Option<PathBuf>,
}

/// Today's rows name runtimes this engine replaces, so they map onto the
/// three that remain: a name ending in `.gguf` is used as written, one
/// containing `110m` is the fast row, today's `parakeet-tdt-0.6b-v3` is the
/// multilingual row, and anything else is the default. Only the default
/// gives way to the fast row on a slow CPU; a model somebody named stays.
pub fn speech_plan(cfg: &Config, data_dir: &Path, physical_cores: usize) -> SpeechPlan {
    let in_models = |file: &str| data_dir.join(SPEECH_SUBDIR).join(file);
    if cfg.stt_model.ends_with(".gguf") {
        let named = Path::new(&cfg.stt_model);
        let model = if named.is_absolute() {
            named.to_path_buf()
        } else {
            in_models(&cfg.stt_model)
        };
        return SpeechPlan {
            model,
            on_slow_cpu: None,
        };
    }
    if cfg.stt_model.contains("110m") {
        return SpeechPlan {
            model: in_models(SPEECH_FAST.file),
            on_slow_cpu: None,
        };
    }
    if is_multilingual(&cfg.stt_model) {
        return SpeechPlan {
            model: in_models(SPEECH_MULTILINGUAL.file),
            on_slow_cpu: None,
        };
    }
    SpeechPlan {
        model: in_models(SPEECH_DEFAULT.file),
        on_slow_cpu: (physical_cores < SLOW_CPU_CORES).then(|| in_models(SPEECH_FAST.file)),
    }
}

/// Whether `stt_model` names the multilingual row. Today's id for it is
/// `parakeet-tdt-0.6b-v3`; `distil-large-v3` is a Whisper name and is not it.
pub fn is_multilingual(stt_model: &str) -> bool {
    stt_model.contains("parakeet") && stt_model.contains("v3")
}

impl SpeechPlan {
    /// Every file the plan may load, the one that is always wanted first.
    pub fn files(&self) -> Vec<&Path> {
        std::iter::once(self.model.as_path())
            .chain(self.on_slow_cpu.as_deref())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(model: &str) -> Config {
        Config {
            stt_model: model.into(),
            ..Config::default()
        }
    }

    #[test]
    fn the_ladder() {
        let data = Path::new("data");
        let models = data.join(SPEECH_SUBDIR);
        let cases = [
            ("distil-small.en", 8, SPEECH_DEFAULT.file, None),
            ("parakeet-tdt-0.6b-v2", 4, SPEECH_DEFAULT.file, None),
            (
                "parakeet-tdt-0.6b-v2",
                3,
                SPEECH_DEFAULT.file,
                Some(SPEECH_FAST.file),
            ),
            ("distil-small.en", 2, SPEECH_DEFAULT.file, Some(SPEECH_FAST.file)),
            ("parakeet-tdt_ctc-110m", 2, SPEECH_FAST.file, None),
            ("parakeet-tdt-0.6b-v2-Q4_K_M.gguf", 2, SPEECH_DEFAULT.file, None),
            ("my-own.gguf", 16, "my-own.gguf", None),
            ("parakeet-tdt-0.6b-v3", 16, SPEECH_MULTILINGUAL.file, None),
            ("parakeet-tdt-0.6b-v3", 2, SPEECH_MULTILINGUAL.file, None),
            ("distil-large-v3", 8, SPEECH_DEFAULT.file, None),
        ];
        for (model, cores, expected, slow) in cases {
            let plan = speech_plan(&cfg(model), data, cores);
            assert_eq!(plan.model, models.join(expected), "{model} on {cores} cores");
            assert_eq!(
                plan.on_slow_cpu,
                slow.map(|f| models.join(f)),
                "{model} on {cores} cores"
            );
        }
        let elsewhere = if cfg!(windows) {
            r"C:\models\mine.gguf"
        } else {
            "/models/mine.gguf"
        };
        assert_eq!(
            speech_plan(&cfg(elsewhere), data, 2).model,
            PathBuf::from(elsewhere)
        );
    }

    #[test]
    fn every_row_can_be_downloaded_and_checked() {
        for model in SPEECH.into_iter().chain(CLEANUP.iter()) {
            assert_eq!(model.sha256.len(), 64, "{}", model.file);
            assert_eq!(model.revision.len(), 40, "{}", model.file);
            assert!(model.size > 100_000_000);
            assert!(model.url().starts_with("https://huggingface.co/"));
            assert!(model.url().ends_with(model.file));
            assert_eq!(
                known(Path::new("anywhere").join(model.file).as_path()),
                Some(model)
            );
        }
        assert_eq!(known(Path::new("my-own.gguf")), None);
        assert_eq!(
            CLEANUP
                .iter()
                .filter(|m| m.no_think)
                .map(|m| m.file)
                .collect::<Vec<_>>(),
            vec!["Qwen3-1.7B-Q4_K_M.gguf"]
        );
        assert_eq!(CLEANUP[3].file, crate::config::DEFAULT_CLEANUP_MODEL);
    }
}
