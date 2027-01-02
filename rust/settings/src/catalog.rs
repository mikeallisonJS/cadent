//! The models a person chooses between, in words: `cadent/models.py`'s
//! table, for the three speech rows this engine has and today's four cleanup
//! rows. A row says where it sits, what it is called, what you get and what
//! it costs. "Recommended" is decided when the list is drawn and never
//! stored, and a row wears one chip at most: a warning beats a badge.

use crate::ctx::Machine;
use crate::view::Choice;
use cadent::config::Config;
use cadent::models::SLOW_CPU_CORES;
use std::path::Path;

pub const RECOMMENDED: &str = "Recommended";
pub const NOT_ENOUGH_MEMORY: &str = "Not enough memory";
pub const MAY_BE_SLOW: &str = "May be slow on this PC";
pub const SET_IN_CONFIG: &str = "Set in config.json";
pub const CHOOSE_A_FILE: &str = "__choose__";

pub struct Row {
    pub id: &'static str,
    pub tier: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub size: &'static str,
    pub params_b: f64,
    pub size_gb: f64,
}

impl Row {
    pub fn title(&self) -> String {
        format!("{} — {}", self.tier, self.name)
    }

    pub fn subtitle(&self) -> String {
        format!("{}  ·  {}", self.blurb, self.size)
    }
}

/// What `stt_model` is set to for each speech row.
pub const SPEECH_DEFAULT_ID: &str = "parakeet-tdt-0.6b-v2";
pub const SPEECH_FAST_ID: &str = "parakeet-tdt_ctc-110m";
/// Today's id for the same row, so a config either app wrote means it.
pub const SPEECH_MULTILINGUAL_ID: &str = "parakeet-tdt-0.6b-v3";

pub const SPEECH: [Row; 3] = [
    Row {
        id: SPEECH_FAST_ID,
        tier: "Fastest",
        name: "Parakeet 110M",
        blurb: "Less accurate. For older or slower PCs.",
        size: "135 MB",
        params_b: 0.11,
        size_gb: 0.14,
    },
    Row {
        id: SPEECH_DEFAULT_ID,
        tier: "Fast and accurate",
        name: "Parakeet v2",
        blurb: "Accurate everyday dictation, and quick.",
        size: "475 MB",
        params_b: 0.6,
        size_gb: 0.48,
    },
    Row {
        id: SPEECH_MULTILINGUAL_ID,
        tier: "Multilingual",
        name: "Parakeet v3",
        blurb: "25 languages. Less accurate than v2 at English.",
        size: "485 MB",
        params_b: 0.6,
        size_gb: 0.49,
    },
];

pub const CLEANUP: [Row; 4] = [
    Row {
        id: "Llama-3.2-1B-Instruct-Q4_K_M.gguf",
        tier: "Fastest",
        name: "Llama 3.2 1B",
        blurb: "Light cleanup with almost no delay. Best on slower PCs.",
        size: "808 MB",
        params_b: 1.0,
        size_gb: 0.81,
    },
    Row {
        id: "Qwen3-1.7B-Q4_K_M.gguf",
        tier: "Fast",
        name: "Qwen3 1.7B",
        blurb: "Better punctuation than the fastest option.",
        size: "1.1 GB",
        params_b: 1.7,
        size_gb: 1.11,
    },
    Row {
        id: "Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        tier: "Balanced",
        name: "Llama 3.2 3B",
        blurb: "Handles messier, more rambling speech well.",
        size: "2.0 GB",
        params_b: 3.0,
        size_gb: 2.02,
    },
    Row {
        id: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        tier: "Best quality",
        name: "Qwen3 4B",
        blurb: "Best cleanup quality. Adds the most delay.",
        size: "2.5 GB",
        params_b: 4.0,
        size_gb: 2.5,
    },
];

const CLEANUP_SLOW_CPU_CORES: usize = 6;
const HEAVY_MODEL_B: f64 = 3.0;
const FREE_RAM_AFTER_LOAD_GB: f64 = 6.0;

/// The speech row a config asks for, as `models::speech_plan` reads it: a
/// name with `110m` in it is the fast row, today's Parakeet v3 is the
/// multilingual row, a `.gguf` is the user's own file, and anything else, a
/// Whisper name from today's list included, is the default.
pub fn speech_row_for(stt_model: &str) -> Option<&'static str> {
    if stt_model.ends_with(".gguf") {
        None
    } else if stt_model.contains("110m") {
        Some(SPEECH_FAST_ID)
    } else if cadent::models::is_multilingual(stt_model) {
        Some(SPEECH_MULTILINGUAL_ID)
    } else {
        Some(SPEECH_DEFAULT_ID)
    }
}

/// The row this machine should take: the fast one where the CPU is slow.
pub fn recommended_speech(machine: &Machine) -> &'static str {
    if machine.physical_cores < SLOW_CPU_CORES {
        SPEECH_FAST_ID
    } else {
        SPEECH_DEFAULT_ID
    }
}

/// Why this machine gets that row, in the wizard's words.
pub fn speech_reason(machine: &Machine) -> String {
    if machine.physical_cores < SLOW_CPU_CORES {
        format!(
            "This PC has {} processor cores, so the smaller model keeps dictation quick.",
            machine.physical_cores
        )
    } else {
        "Runs on the graphics card where one works, and on the processor where it doesn't.".to_string()
    }
}

/// The speech list and the value that is chosen in it.
pub fn speech_choices(config: &Config, machine: &Machine) -> (Vec<Choice>, String) {
    let recommended = recommended_speech(machine);
    let mut choices: Vec<Choice> = SPEECH
        .iter()
        .map(|row| Choice {
            value: row.id.into(),
            title: row.title(),
            subtitle: row.subtitle(),
            chip: if row.id == recommended {
                RECOMMENDED.into()
            } else {
                String::new()
            },
            warn: false,
            enabled: true,
        })
        .collect();
    let current = match speech_row_for(&config.stt_model) {
        Some(row) => row.to_string(),
        None => {
            let name = Path::new(&config.stt_model)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            choices.push(Choice {
                value: config.stt_model.clone(),
                title: name,
                subtitle: SET_IN_CONFIG.into(),
                enabled: true,
                ..Choice::default()
            });
            config.stt_model.clone()
        }
    };
    (choices, current)
}

/// What to say about a cleanup row on this machine, or nothing. Memory
/// outranks speed: slow is a complaint, out of memory is the machine
/// swapping in the middle of a dictation.
pub fn cleanup_warning(row: &Row, machine: &Machine) -> &'static str {
    let Some(ram_gb) = machine.ram_gb else {
        return "";
    };
    if ram_gb - row.size_gb < FREE_RAM_AFTER_LOAD_GB {
        return NOT_ENOUGH_MEMORY;
    }
    if !machine.metal_gpu && machine.physical_cores < CLEANUP_SLOW_CPU_CORES && row.params_b >= HEAVY_MODEL_B
    {
        return MAY_BE_SLOW;
    }
    ""
}

/// The biggest row with nothing to warn about, or the smallest when every
/// row has: the weakest machine needs the steer most.
pub fn recommended_cleanup(machine: &Machine) -> &'static str {
    CLEANUP
        .iter()
        .rev()
        .find(|row| cleanup_warning(row, machine).is_empty())
        .unwrap_or(&CLEANUP[0])
        .id
}

pub fn cleanup_row(model_path: &str) -> Option<&'static Row> {
    let name = Path::new(model_path).file_name()?.to_str()?;
    CLEANUP.iter().find(|row| row.id == name)
}

/// The cleanup list and the value chosen in it: the four rows, the user's
/// own file when the config names one, and "Choose a file…" last.
pub fn cleanup_choices(config: &Config, machine: &Machine) -> (Vec<Choice>, String) {
    let recommended = recommended_cleanup(machine);
    let mut choices: Vec<Choice> = CLEANUP
        .iter()
        .map(|row| {
            let warning = cleanup_warning(row, machine);
            Choice {
                value: row.id.into(),
                title: row.title(),
                subtitle: row.subtitle(),
                chip: if !warning.is_empty() {
                    warning.into()
                } else if row.id == recommended {
                    RECOMMENDED.into()
                } else {
                    String::new()
                },
                warn: !warning.is_empty(),
                enabled: true,
            }
        })
        .collect();
    let configured = &config.llm_model_path;
    let current = match cleanup_row(configured) {
        Some(row) => row.id.to_string(),
        None => {
            if !configured.is_empty() {
                choices.push(Choice {
                    value: configured.clone(),
                    title: Path::new(configured)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    subtitle: "Your own file".into(),
                    enabled: true,
                    ..Choice::default()
                });
            }
            configured.clone()
        }
    };
    choices.push(Choice {
        value: CHOOSE_A_FILE.into(),
        title: "Choose a file…".into(),
        subtitle: "Use your own GGUF model".into(),
        enabled: true,
        ..Choice::default()
    });
    (choices, current)
}

/// Every row here must be one the downloader knows, or picking it would
/// name a file nothing can fetch.
#[cfg(test)]
pub fn downloadable(id: &str) -> bool {
    cadent::models::known(Path::new(id)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadent::models;

    fn machine(ram_gb: f64, cores: usize) -> Machine {
        Machine {
            ram_gb: Some(ram_gb),
            physical_cores: cores,
            metal_gpu: false,
            work_area_aspect: 1.78,
        }
    }

    fn chips(choices: &[Choice]) -> Vec<&str> {
        choices.iter().map(|choice| choice.chip.as_str()).collect()
    }

    #[test]
    fn every_cleanup_row_can_be_downloaded() {
        for row in &CLEANUP {
            assert!(downloadable(row.id), "{}", row.id);
        }
    }

    #[test]
    fn the_speech_rows_are_the_three_files_the_engine_loads() {
        let mut config = Config::default();
        for (id, file) in [
            (SPEECH_DEFAULT_ID, models::SPEECH_DEFAULT.file),
            (SPEECH_FAST_ID, models::SPEECH_FAST.file),
            (SPEECH_MULTILINGUAL_ID, models::SPEECH_MULTILINGUAL.file),
        ] {
            config.stt_model = id.into();
            let plan = models::speech_plan(&config, Path::new("/data"), 16);
            assert!(plan.model.ends_with(file), "{id}");
            assert_eq!(speech_row_for(id), Some(id));
        }
    }

    #[test]
    fn a_model_from_todays_list_shows_as_the_default_row() {
        let mut config = Config::default();
        assert_eq!(config.stt_model, "distil-small.en");
        let (choices, current) = speech_choices(&config, &machine(32.0, 8));
        assert_eq!(choices.len(), 3);
        assert_eq!(current, SPEECH_DEFAULT_ID);
        config.stt_model = "distil-large-v3".into();
        assert_eq!(speech_choices(&config, &machine(32.0, 8)).1, SPEECH_DEFAULT_ID);
        config.stt_model = "C:/models/mine.gguf".into();
        let (choices, current) = speech_choices(&config, &machine(32.0, 8));
        assert_eq!(choices.len(), 4);
        assert_eq!(current, "C:/models/mine.gguf");
        assert_eq!(choices[3].title, "mine.gguf");
        assert_eq!(choices[3].subtitle, SET_IN_CONFIG);
    }

    #[test]
    fn todays_multilingual_row_is_the_multilingual_row_and_is_never_the_recommended_one() {
        let config = Config {
            stt_model: "parakeet-tdt-0.6b-v3".into(),
            ..Config::default()
        };
        for cores in [2, 8, 32] {
            let (choices, current) = speech_choices(&config, &machine(32.0, cores));
            assert_eq!(current, SPEECH_MULTILINGUAL_ID);
            let row = choices
                .iter()
                .find(|c| c.value == SPEECH_MULTILINGUAL_ID)
                .unwrap();
            assert_eq!(row.title, "Multilingual — Parakeet v3");
            assert!(row.subtitle.starts_with("25 languages."));
            assert_eq!(row.chip, "");
        }
    }

    #[test]
    fn the_recommended_speech_row_follows_the_cpu() {
        let (choices, _) = speech_choices(&Config::default(), &machine(32.0, 8));
        assert_eq!(chips(&choices), vec!["", RECOMMENDED, ""]);
        let (choices, _) = speech_choices(&Config::default(), &machine(32.0, 2));
        assert_eq!(chips(&choices), vec![RECOMMENDED, "", ""]);
    }

    #[test]
    fn a_cleanup_row_wears_one_chip_and_a_warning_beats_the_badge() {
        let (roomy, _) = cleanup_choices(&Config::default(), &machine(32.0, 8));
        assert_eq!(chips(&roomy), vec!["", "", "", RECOMMENDED, ""]);
        let (tight, _) = cleanup_choices(&Config::default(), &machine(8.0, 8));
        assert_eq!(
            chips(&tight),
            vec!["", RECOMMENDED, NOT_ENOUGH_MEMORY, NOT_ENOUGH_MEMORY, ""]
        );
        assert!(tight[2].warn && !tight[1].warn);
        let (slow, _) = cleanup_choices(&Config::default(), &machine(32.0, 4));
        assert_eq!(chips(&slow), vec!["", RECOMMENDED, MAY_BE_SLOW, MAY_BE_SLOW, ""]);
        let (starved, _) = cleanup_choices(&Config::default(), &machine(4.0, 2));
        assert_eq!(starved[0].chip, NOT_ENOUGH_MEMORY);
        assert_eq!(recommended_cleanup(&machine(4.0, 2)), CLEANUP[0].id);
    }

    #[test]
    fn a_machine_whose_memory_is_unknown_is_warned_about_nothing() {
        let unknown = Machine {
            ram_gb: None,
            ..machine(0.0, 2)
        };
        assert!(CLEANUP
            .iter()
            .all(|row| cleanup_warning(row, &unknown).is_empty()));
    }

    #[test]
    fn metal_drops_the_core_test_and_keeps_the_memory_test() {
        let mac = Machine {
            metal_gpu: true,
            ..machine(32.0, 4)
        };
        assert_eq!(cleanup_warning(&CLEANUP[3], &mac), "");
        let small_mac = Machine {
            metal_gpu: true,
            ..machine(8.0, 4)
        };
        assert_eq!(cleanup_warning(&CLEANUP[3], &small_mac), NOT_ENOUGH_MEMORY);
    }

    #[test]
    fn the_configured_cleanup_model_is_selected_and_an_own_file_gets_a_row() {
        let mut config = Config {
            llm_model_path: "C:/data/models/llm/Qwen3-1.7B-Q4_K_M.gguf".into(),
            ..Config::default()
        };
        let (choices, current) = cleanup_choices(&config, &machine(32.0, 8));
        assert_eq!(current, "Qwen3-1.7B-Q4_K_M.gguf");
        assert_eq!(choices.last().unwrap().value, CHOOSE_A_FILE);
        config.llm_model_path = "D:/gguf/my-model.gguf".into();
        let (choices, current) = cleanup_choices(&config, &machine(32.0, 8));
        assert_eq!(current, "D:/gguf/my-model.gguf");
        assert_eq!(choices[4].title, "my-model.gguf");
        assert_eq!(choices[4].subtitle, "Your own file");
        assert_eq!(choices[5].title, "Choose a file…");
    }
}
