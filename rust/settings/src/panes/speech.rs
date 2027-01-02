//! TEXT ▸ Speech & cleanup: the two model choices, each one control, with
//! the runtimes behind "Show advanced".
//!
//! Picking a speech model downloads one, so the bar, the caption and the
//! cancel the wizard has are here too.

use crate::catalog::{self, CHOOSE_A_FILE};
use crate::ctx::Ctx;
use crate::download::{DownloadState, Pressed};
use crate::view::{self, row, Action, Choice, Item, Page};
use cadent::cleanup;
use cadent::link::ToResident;
use serde_json::json;

pub const STT_HINT: &str = "Speech engine restarts when you pick a model (~2 s)";
pub const LLM_HINT: &str = "The cleanup model reloads when you change this (~3 s)";
pub const MIN_KEPT_TITLE: &str = "Cleanup must keep at least";
pub const MIN_KEPT_DESC: &str = "How much of what you said a cleanup has to keep, not counting filler words and repeats. Higher: a cleanup that drops more is thrown away and your words go in as spoken. Lower: cleanup may trim more.";
pub const ADVANCED_SHOW: &str = "Show advanced";
pub const ADVANCED_HIDE: &str = "Hide advanced";

pub fn runtimes() -> Vec<Choice> {
    vec![
        Choice::plain("auto", "Automatic — use the GPU if it works"),
        Choice::plain("cpu", "Processor only"),
    ]
}

#[derive(Debug, Default)]
pub struct Speech {
    pub download: DownloadState,
    pub advanced: bool,
}

impl Speech {
    fn needs_a_download(&self, ctx: &Ctx) -> bool {
        self.download.failed || !ctx.speech_model_downloaded()
    }

    pub fn build(&self, ctx: &Ctx) -> Vec<Item> {
        let mut page = Page::new();
        page.add(view::title("Speech & cleanup"));
        page.add(view::caps("Speech recognition"));
        let (speech, current) = catalog::speech_choices(&ctx.config, &ctx.machine);
        page.card(vec![(
            true,
            row("stt_model", "Speech model")
                .desc("Everything runs on this PC. Nothing is uploaded.")
                .hint(STT_HINT)
                .model(speech, &current),
        )]);
        let running = self.download.downloading;
        page.maybe(
            running || self.needs_a_download(ctx),
            view::buttons(vec![
                Action::new("download", self.download.button())
                    .kind("accent")
                    .enabled(!self.download.cancelling),
                Action::stretch(),
            ]),
        );
        page.maybe(
            running,
            view::progress("Download progress", self.download.percent()),
        );
        let status = self.download.status();
        page.maybe(!status.is_empty(), view::text(&status, "hint"));
        page.gap(view::GAP);
        page.add(view::caps("AI cleanup"));
        let (cleanup, current) = catalog::cleanup_choices(&ctx.config, &ctx.machine);
        page.card(vec![
            (
                true,
                row("cleanup_mode", "Clean up transcripts before inserting them")
                    .desc("A local LLM removes filler words and fixes punctuation")
                    .check(ctx.config.cleanup_mode),
            ),
            (
                true,
                row("llm_model_path", "Cleanup model")
                    .desc("Bigger models clean up better and take longer")
                    .hint(LLM_HINT)
                    .model(cleanup, &current),
            ),
            (
                true,
                row("cleanup_min_kept", MIN_KEPT_TITLE).desc(MIN_KEPT_DESC).spin(
                    (ctx.config.cleanup_min_kept * 100.0).round() as i32,
                    (cleanup::MIN_KEPT_RANGE.0 * 100.0).round() as i32,
                    (cleanup::MIN_KEPT_RANGE.1 * 100.0).round() as i32,
                    5,
                    " %",
                ),
            ),
        ]);
        page.gap(view::GAP);
        page.add(view::buttons(vec![
            Action::link(
                "advanced",
                if self.advanced {
                    ADVANCED_HIDE
                } else {
                    ADVANCED_SHOW
                },
            ),
            Action::stretch(),
        ]));
        page.card(vec![
            (
                self.advanced && ctx.facts.show_runtime_combo,
                row("stt_device", "Speech runtime")
                    .desc("Automatic uses the graphics card and falls back to the processor if it can't.")
                    .hint(STT_HINT)
                    .combo(runtimes(), &ctx.config.stt_device),
            ),
            (
                self.advanced,
                row("llm_runtime", "Cleanup runtime")
                    .desc("Cleanup is much faster on a graphics card.")
                    .hint(LLM_HINT)
                    .combo(runtimes(), &ctx.config.llm_runtime),
            ),
        ]);
        page.items
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, _text: &str) -> bool {
        match id {
            "stt_model" => {
                let (choices, current) = catalog::speech_choices(&ctx.config, &ctx.machine);
                let Some(choice) = choices.get(number as usize) else {
                    return true;
                };
                if choice.value != current {
                    ctx.set(&[
                        ("stt_engine", json!("parakeet")),
                        ("stt_model", json!(choice.value)),
                    ]);
                    self.download.forget();
                }
            }
            "download" => match self.download.press() {
                Pressed::Start => ctx.shell.tell(ToResident::Download),
                Pressed::Cancel => ctx.shell.tell(ToResident::CancelDownload),
                Pressed::Nothing => {}
            },
            "cleanup_mode" => ctx.set(&[("cleanup_mode", json!(number != 0))]),
            "llm_model_path" => {
                let (choices, current) = catalog::cleanup_choices(&ctx.config, &ctx.machine);
                let Some(choice) = choices.get(number as usize) else {
                    return true;
                };
                if choice.value == CHOOSE_A_FILE {
                    if let Some(file) = ctx.shell.choose_file(&ctx.llm_dir()) {
                        ctx.set(&[("llm_model_path", json!(file.to_string_lossy()))]);
                    }
                } else if choice.value != current {
                    let path = if catalog::cleanup_row(&choice.value).is_some() {
                        ctx.llm_dir().join(&choice.value).to_string_lossy().into_owned()
                    } else {
                        choice.value.clone()
                    };
                    ctx.set(&[("llm_model_path", json!(path))]);
                }
            }
            "cleanup_min_kept" => {
                let (least, most) = cleanup::MIN_KEPT_RANGE;
                let share = (f64::from(number) / 100.0).clamp(least, most);
                if share != ctx.config.cleanup_min_kept {
                    ctx.set(&[("cleanup_min_kept", json!(share))]);
                }
            }
            "advanced" => self.advanced = !self.advanced,
            "stt_device" | "llm_runtime" => {
                if let Some(runtime) = runtimes().get(number as usize) {
                    ctx.set(&[(id, json!(runtime.value))]);
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{RECOMMENDED, SPEECH_DEFAULT_ID, SPEECH_FAST_ID};
    use crate::ctx::testing::{ctx, ctx_on, raw_config};
    use crate::download::{CANCELLED, CANCELLING, CANCEL_DOWNLOAD, DOWNLOAD, READY};
    use crate::view::testing::{action, find, has, words};
    use cadent::facts::{Os, Session};

    fn with_model(ctx: &Ctx) {
        for file in ctx.speech_files() {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"x").unwrap();
        }
    }

    #[test]
    fn the_page_reads_as_todays_does() {
        let (ctx, _) = ctx("speech-copy");
        let said = words(&Speech::default().build(&ctx));
        for expected in [
            "Speech & cleanup",
            "SPEECH RECOGNITION",
            "Speech model",
            "Everything runs on this PC. Nothing is uploaded.",
            STT_HINT,
            "AI CLEANUP",
            "Clean up transcripts before inserting them",
            "A local LLM removes filler words and fixes punctuation",
            "Cleanup model",
            "Bigger models clean up better and take longer",
            LLM_HINT,
            ADVANCED_SHOW,
        ] {
            assert!(said.contains(expected), "missing {expected:?}");
        }
    }

    #[test]
    fn each_model_choice_is_one_control_with_two_line_rows() {
        let (ctx, _) = ctx("speech-rows");
        let items = Speech::default().build(&ctx);
        let speech = find(&items, "stt_model");
        assert_eq!(speech.control, "model");
        assert_eq!(speech.choices.len(), 3);
        assert_eq!(speech.choices[1].title, "Fast and accurate — Parakeet v2");
        assert_eq!(speech.choices[1].chip, RECOMMENDED);
        assert!(speech.choices[1].subtitle.ends_with("475 MB"));
        let cleanup = find(&items, "llm_model_path");
        assert_eq!(cleanup.control, "model");
        assert_eq!(cleanup.choices.len(), 5);
        assert_eq!(cleanup.chosen(), "Qwen3-4B-Instruct-2507-Q4_K_M.gguf");
    }

    #[test]
    fn picking_a_speech_model_writes_it_and_its_engine() {
        let (mut ctx, log) = ctx("speech-pick");
        let mut pane = Speech::default();
        pane.act(&mut ctx, "stt_model", 0, "");
        assert_eq!(raw_config(&ctx)["stt_model"], json!(SPEECH_FAST_ID));
        assert_eq!(raw_config(&ctx)["stt_engine"], json!("parakeet"));
        assert_eq!(find(&pane.build(&ctx), "stt_model").chosen(), SPEECH_FAST_ID);
        assert_eq!(log.borrow().told, vec![ToResident::Changed]);
        pane.act(&mut ctx, "stt_model", 0, "");
        assert_eq!(log.borrow().told.len(), 1, "the same row again writes nothing");
        pane.act(&mut ctx, "stt_model", 1, "");
        assert_eq!(ctx.config.stt_model, SPEECH_DEFAULT_ID);
    }

    #[test]
    fn the_download_button_shows_only_while_there_is_something_to_fetch() {
        let (ctx, _) = ctx("speech-button");
        let pane = Speech::default();
        assert_eq!(action(&pane.build(&ctx), "download").label, DOWNLOAD);
        with_model(&ctx);
        assert!(!words(&pane.build(&ctx)).contains(DOWNLOAD));
    }

    #[test]
    fn a_download_can_be_watched_and_stopped() {
        let (mut ctx, log) = ctx("speech-download");
        let mut pane = Speech::default();
        pane.act(&mut ctx, "download", 0, "");
        assert_eq!(log.borrow().told, vec![ToResident::Download]);
        pane.download.progress(130_000_000, 475_000_000);
        let items = pane.build(&ctx);
        assert_eq!(action(&items, "download").label, CANCEL_DOWNLOAD);
        assert!(words(&items).contains("Downloading… 130 MB of 475 MB"));
        let bar = items.iter().find(|item| item.kind == "progress").unwrap();
        assert_eq!((bar.number, bar.title.as_str()), (27, "Download progress"));
        pane.act(&mut ctx, "download", 0, "");
        assert_eq!(log.borrow().told.last(), Some(&ToResident::CancelDownload));
        let items = pane.build(&ctx);
        assert!(!action(&items, "download").enabled);
        assert!(words(&items).contains(CANCELLING));
        pane.act(&mut ctx, "download", 0, "");
        assert_eq!(log.borrow().told.len(), 2, "a second cancel is not sent");
        pane.download.cancelled();
        let items = pane.build(&ctx);
        assert!(words(&items).contains(CANCELLED));
        assert_eq!(action(&items, "download").label, DOWNLOAD);
        assert!(!items.iter().any(|item| item.kind == "progress"));
    }

    #[test]
    fn a_finished_download_says_so_and_a_failed_one_offers_another_go() {
        let (ctx, _) = ctx("speech-finish");
        let mut pane = Speech::default();
        with_model(&ctx);
        pane.download.started();
        pane.download.finished(true, "");
        let items = pane.build(&ctx);
        assert!(words(&items).contains(READY));
        assert!(!words(&items).contains(DOWNLOAD));
        pane.download.started();
        pane.download.finished(false, "the server said 503");
        let items = pane.build(&ctx);
        assert!(words(&items).contains("Download failed: the server said 503"));
        assert_eq!(action(&items, "download").label, DOWNLOAD);
    }

    #[test]
    fn the_page_keeps_its_shape_through_a_download() {
        let (ctx, _) = ctx("speech-shape");
        let mut pane = Speech::default();
        let idle = pane.build(&ctx).len();
        pane.download.started();
        assert_eq!(pane.build(&ctx).len(), idle);
        pane.advanced = true;
        assert_eq!(pane.build(&ctx).len(), idle);
    }

    #[test]
    fn the_runtimes_stay_behind_advanced() {
        let (mut ctx, _) = ctx("speech-advanced");
        let mut pane = Speech::default();
        assert!(!has(&pane.build(&ctx), "stt_device"));
        pane.act(&mut ctx, "advanced", 0, "");
        let items = pane.build(&ctx);
        assert_eq!(action(&items, "advanced").label, ADVANCED_HIDE);
        assert_eq!(find(&items, "stt_device").title, "Speech runtime");
        assert_eq!(
            find(&items, "llm_runtime").desc,
            "Cleanup is much faster on a graphics card."
        );
        pane.act(&mut ctx, "stt_device", 1, "");
        pane.act(&mut ctx, "llm_runtime", 1, "");
        assert_eq!(raw_config(&ctx)["stt_device"], json!("cpu"));
        assert_eq!(raw_config(&ctx)["llm_runtime"], json!("cpu"));
        pane.act(&mut ctx, "advanced", 0, "");
        assert!(!has(&pane.build(&ctx), "llm_runtime"));
    }

    #[test]
    fn how_much_a_cleanup_must_keep_is_a_percentage_written_as_a_share() {
        let (mut ctx, log) = ctx("speech-kept");
        let mut pane = Speech::default();
        let items = pane.build(&ctx);
        let spin = find(&items, "cleanup_min_kept");
        assert_eq!(spin.title, MIN_KEPT_TITLE);
        assert!(spin.desc.contains("Higher") && spin.desc.contains("Lower"));
        assert_eq!(
            (spin.number, spin.minimum, spin.maximum, spin.step),
            (70, 40, 100, 5)
        );
        assert_eq!(spin.suffix, " %");
        pane.act(&mut ctx, "cleanup_min_kept", 85, "");
        assert_eq!(raw_config(&ctx)["cleanup_min_kept"], json!(0.85));
        assert_eq!(find(&pane.build(&ctx), "cleanup_min_kept").number, 85);
        let told = log.borrow().told.len();
        pane.act(&mut ctx, "cleanup_min_kept", 85, "");
        assert_eq!(log.borrow().told.len(), told, "the same value writes nothing");
        pane.act(&mut ctx, "cleanup_min_kept", 10, "");
        assert_eq!(raw_config(&ctx)["cleanup_min_kept"], json!(0.4));
    }

    #[test]
    fn a_mac_has_no_speech_runtime_to_choose() {
        let (ctx, _) = ctx_on("speech-mac", Os::Mac, Session::whole());
        let pane = Speech {
            advanced: true,
            ..Speech::default()
        };
        let items = pane.build(&ctx);
        assert!(!has(&items, "stt_device"));
        assert!(has(&items, "llm_runtime"));
    }

    #[test]
    fn a_cleanup_row_is_stored_as_a_path_under_the_models_folder() {
        let (mut ctx, _) = ctx("speech-llm");
        let mut pane = Speech::default();
        pane.act(&mut ctx, "llm_model_path", 0, "");
        let stored = ctx.config.llm_model_path.replace('\\', "/");
        assert!(
            stored.ends_with("models/llm/Llama-3.2-1B-Instruct-Q4_K_M.gguf"),
            "{stored}"
        );
        assert_eq!(
            find(&pane.build(&ctx), "llm_model_path").chosen(),
            "Llama-3.2-1B-Instruct-Q4_K_M.gguf"
        );
    }

    #[test]
    fn choose_a_file_asks_for_one_and_a_cancel_changes_nothing() {
        let (mut ctx, log) = ctx("speech-file");
        let mut pane = Speech::default();
        let before = ctx.config.llm_model_path.clone();
        pane.act(&mut ctx, "llm_model_path", 4, "");
        assert_eq!(ctx.config.llm_model_path, before);
        assert!(log.borrow().told.is_empty());
        log.borrow_mut().file = Some("D:/gguf/mine.gguf".into());
        pane.act(&mut ctx, "llm_model_path", 4, "");
        assert_eq!(ctx.config.llm_model_path, "D:/gguf/mine.gguf");
        let items = pane.build(&ctx);
        let combo = find(&items, "llm_model_path");
        assert_eq!(combo.choices.len(), 6);
        assert_eq!(combo.chosen(), "D:/gguf/mine.gguf");
        assert_eq!(combo.choices[4].title, "mine.gguf");
    }

    #[test]
    fn cleanup_is_switched_from_here_too() {
        let (mut ctx, _) = ctx("speech-cleanup");
        let mut pane = Speech::default();
        pane.act(&mut ctx, "cleanup_mode", 1, "");
        assert_eq!(raw_config(&ctx)["cleanup_mode"], json!(true));
        assert!(find(&pane.build(&ctx), "cleanup_mode").checked);
    }
}
