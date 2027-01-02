//! The first-run wizard: linear pages with Back and Next, ending in a setup
//! that can dictate. The one place Cadent opens a window unasked, because
//! the user asked for setup.
//!
//! Two rules do most of the work. Finish cannot be reached without a model,
//! but the model page can be skipped: Next waits for a download, and "Skip
//! for now" is beside it for a machine with no network. Skipping is not
//! completing. And closing or cancelling leaves Cadent in the tray with
//! dictation off and "Finish setup…" first in its menu.

use crate::catalog;
use crate::ctx::Ctx;
use crate::download::{DownloadState, Pressed};
use crate::view::{self, row, Action, Choice, Item, Page};
use cadent::facts::describe_combo;
use cadent::link::{ToResident, ToWindow, Window};
use cadent::platform::Tier;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Basics,
    Permission,
    Model,
    Hotkey,
    Done,
}

pub const SKIP_MODEL_HINT: &str = "No connection right now? Skip this for now — Cadent stays in the tray with dictation off, and you can download a model later from Settings › Speech & cleanup.";
pub const SKIPPED_TITLE: &str = "Almost set up";
pub const NO_MODEL_YET: &str = "Dictation stays off until a speech model is downloaded. Open Settings › Speech & cleanup when you're online, or pick \"Finish setup…\" from the tray menu to come back here.";
pub const WELCOME: &str = "Hold a key, speak, release — Cadent types what you said. Everything runs on this PC; nothing you dictate is uploaded.";
pub const MODEL_LEAD: &str = "Cadent downloads one speech model from Hugging Face. After that it never touches the network to transcribe.";
pub const ALREADY_INSTALLED: &str = "A speech model is already installed.";
const SPEECH_MODEL: &str = "speech model";

impl Step {
    pub fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome to Cadent",
            Step::Basics => "Microphone & basics",
            Step::Permission => "Accessibility permission",
            Step::Model => "Speech model",
            Step::Hotkey => "Your dictation hotkey",
            Step::Done => "You're set up",
        }
    }
}

/// Everything the window's frame shows around a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub heading: String,
    pub dots: String,
    pub status: String,
    pub can_back: bool,
    pub can_skip: bool,
    pub can_next: bool,
    pub next_label: &'static str,
}

#[derive(Debug)]
pub struct Wizard {
    index: usize,
    permission_needed: bool,
    pub model_downloaded: bool,
    pub download: DownloadState,
    /// The speech row chosen on the model page.
    chosen: String,
    /// What the pill last said, for the hotkey page.
    status: String,
    completed: bool,
    /// A dictation is recording, so the microphone is its and not the
    /// meter's.
    dictating: bool,
}

fn any_speech_model(ctx: &Ctx) -> bool {
    let models = ctx.data_dir.join(cadent::models::SPEECH_SUBDIR);
    cadent::models::SPEECH
        .iter()
        .any(|model| models.join(model.file).is_file())
        || (ctx.config.stt_model.ends_with(".gguf") && ctx.speech_model_downloaded())
}

impl Wizard {
    pub fn new(ctx: &Ctx) -> Wizard {
        let mut wizard = Wizard {
            index: 0,
            permission_needed: ctx.facts.permission.is_some() && !ctx.standing.permission_granted,
            model_downloaded: any_speech_model(ctx),
            download: DownloadState::default(),
            chosen: catalog::recommended_speech(&ctx.machine).to_string(),
            status: String::new(),
            completed: false,
            dictating: false,
        };
        if ctx.standing.downloading.as_deref() == Some(SPEECH_MODEL) {
            wizard.download.started();
        }
        wizard
    }

    /// The pages in order. The permission page is there only where a grant
    /// was missing when the wizard opened.
    pub fn steps(&self) -> Vec<Step> {
        [
            Step::Welcome,
            Step::Basics,
            Step::Permission,
            Step::Model,
            Step::Hotkey,
            Step::Done,
        ]
        .into_iter()
        .filter(|step| *step != Step::Permission || self.permission_needed)
        .collect()
    }

    pub fn step(&self) -> Step {
        self.steps()[self.index]
    }

    /// A window is told how the grant stands a moment after it opens, not
    /// before. If it turns out to be missing, the permission page joins the
    /// pages then, and whoever is already past its place stays on the page
    /// they were reading.
    fn learn_the_grant(&mut self, missing: bool) {
        if !missing || self.permission_needed {
            return;
        }
        let reading = self.step();
        self.permission_needed = true;
        self.index = self
            .steps()
            .iter()
            .position(|step| *step == reading)
            .unwrap_or(self.index);
    }

    /// Go straight to a page, for a picture of it.
    pub fn jump(&mut self, to: usize) {
        self.index = to.min(self.steps().len() - 1);
    }

    /// Go straight to the permission page as it is when the grant is
    /// missing, for a picture of it where the grant is there.
    pub fn jump_to_permission(&mut self) {
        self.learn_the_grant(true);
        self.index = self
            .steps()
            .iter()
            .position(|step| *step == Step::Permission)
            .unwrap_or(0);
    }

    /// Only the model page holds anyone back: Next waits for a model.
    pub fn can_advance(&self) -> bool {
        self.step() != Step::Model || self.model_downloaded
    }

    /// Skip leaves while a download runs, for the reason Escape does:
    /// walking off a running download is a lost download.
    pub fn can_skip(&self) -> bool {
        match self.step() {
            Step::Model => !self.download.downloading,
            Step::Hotkey => true,
            _ => false,
        }
    }

    pub fn can_cancel(&self) -> bool {
        !self.download.downloading
    }

    pub fn wants_meter(&self) -> bool {
        self.step() == Step::Basics && !self.dictating
    }

    #[cfg(test)]
    pub fn completed(&self) -> bool {
        self.completed
    }

    /// What a screen reader should be told when it changes: the page, as
    /// today's wizard announces it, and what the page itself reports.
    pub fn alerts(&self, ctx: &Ctx) -> crate::announce::Alerts {
        let frame = self.frame();
        let granted = match (&ctx.facts.permission, self.step()) {
            (Some(permission), Step::Permission) if ctx.standing.permission_granted => permission.granted,
            _ => "",
        };
        vec![
            ("page", format!("{} — {}", frame.dots, frame.heading)),
            ("permission", granted.to_string()),
            ("download", self.download.alert()),
            ("status", frame.status),
        ]
    }

    pub fn frame(&self) -> Frame {
        let steps = self.steps();
        let step = self.step();
        Frame {
            heading: if step == Step::Done && !self.model_downloaded {
                SKIPPED_TITLE.to_string()
            } else {
                step.title().to_string()
            },
            dots: format!("Step {} of {}", self.index + 1, steps.len()),
            status: if step == Step::Hotkey {
                self.status.clone()
            } else {
                String::new()
            },
            can_back: self.index > 0,
            can_skip: self.can_skip(),
            can_next: self.can_advance(),
            next_label: if step == Step::Done { "Finish" } else { "Next" },
        }
    }

    fn microphones(ctx: &Ctx) -> Vec<Choice> {
        std::iter::once(Choice::plain("", "System default"))
            .chain(ctx.devices.iter().map(|name| Choice::plain(name, name)))
            .collect()
    }

    fn hotkey(ctx: &Ctx) -> String {
        let stored = &ctx.config.hotkey;
        let combo = if ctx.facts.chords_need_key && cadent::keys::is_modifier_only(stored) {
            ctx.facts.default_combo
        } else {
            stored.as_str()
        };
        describe_combo(combo, ctx.facts.modifier_captions)
    }

    pub fn items(&self, ctx: &Ctx) -> Vec<Item> {
        let mut page = Page::new();
        match self.step() {
            Step::Welcome => {
                page.add(view::text(WELCOME, "plain"));
            }
            Step::Basics => {
                page.card(vec![
                    (
                        true,
                        row("input_device", "Microphone")
                            .desc("Which input device dictation records from")
                            .combo(
                                Wizard::microphones(ctx),
                                ctx.config.input_device.as_deref().unwrap_or(""),
                            ),
                    ),
                    (
                        true,
                        row("meter", "Say something to check it")
                            .desc("The bars follow your voice")
                            .meter(),
                    ),
                    (
                        true,
                        row("autostart", ctx.facts.autostart_label)
                            .desc("Run Cadent when you sign in")
                            .check(ctx.config.autostart),
                    ),
                ]);
            }
            Step::Permission => {
                if let Some(permission) = &ctx.facts.permission {
                    page.add(view::text(permission.wizard_body, "plain"));
                    page.add(view::buttons(vec![
                        Action::new("permission.ask", permission.action_label),
                        Action::stretch(),
                    ]));
                    page.add(view::text(
                        if ctx.standing.permission_granted {
                            permission.granted
                        } else {
                            permission.waiting
                        },
                        "hint",
                    ));
                }
            }
            Step::Model => {
                page.add(view::text(MODEL_LEAD, "plain"));
                let (choices, _) = catalog::speech_choices(&ctx.config, &ctx.machine);
                let choices: Vec<Choice> = choices
                    .into_iter()
                    .filter(|choice| catalog::SPEECH.iter().any(|row| row.id == choice.value))
                    .collect();
                page.card(vec![(
                    true,
                    row("model", "Model")
                        .desc(&catalog::speech_reason(&ctx.machine))
                        .model(choices, &self.chosen),
                )]);
                let running = self.download.downloading;
                page.add(view::buttons(vec![
                    Action::new("download", self.download.button())
                        .kind("accent")
                        .enabled(!self.download.cancelling),
                    Action::stretch(),
                ]));
                page.maybe(
                    running,
                    view::progress("Download progress", self.download.percent()),
                );
                let status = match self.download.status() {
                    status if !status.is_empty() => status,
                    _ if self.model_downloaded => ALREADY_INSTALLED.to_string(),
                    _ => String::new(),
                };
                page.maybe(!status.is_empty(), view::text(&status, "hint"));
                page.maybe(
                    !running && !self.model_downloaded,
                    view::text(SKIP_MODEL_HINT, "hint"),
                );
            }
            Step::Hotkey => {
                page.add(view::text(
                    &format!(
                        "Hold {}, say something, then let go. Cadent types it wherever your cursor is.",
                        Wizard::hotkey(ctx)
                    ),
                    "plain",
                ));
                page.add(view::buttons(vec![
                    Action::new("change_hotkey", "Change hotkey…"),
                    Action::stretch(),
                ]));
            }
            Step::Done => {
                let model = if self.model_downloaded {
                    let (choices, current) = catalog::speech_choices(&ctx.config, &ctx.machine);
                    choices
                        .into_iter()
                        .find(|choice| choice.value == current)
                        .map(|choice| choice.title)
                        .unwrap_or(current)
                } else {
                    "none yet".to_string()
                };
                page.add(view::text(
                    &format!(
                        "Microphone: {}\nSpeech model: {model}\nHotkey: hold {} and speak.",
                        ctx.config.input_device.as_deref().unwrap_or("System default"),
                        Wizard::hotkey(ctx)
                    ),
                    "plain",
                ));
                page.maybe(!self.model_downloaded, view::text(NO_MODEL_YET, "hint"));
                let summary = ctx.facts.support_tier_summary.clone().unwrap_or_default();
                page.maybe(
                    ctx.session.tier != Tier::Whole && !summary.is_empty(),
                    view::text(&summary, "hint"),
                );
            }
        }
        page.items
    }

    fn forward(&mut self, ctx: &mut Ctx) {
        if self.step() == Step::Done {
            self.completed = self.model_downloaded;
            ctx.shell.tell(ToResident::SetupFinished {
                complete: self.completed,
            });
            ctx.shell.close();
            return;
        }
        self.index = (self.index + 1).min(self.steps().len() - 1);
    }

    /// The window is going away by its own close button or by Escape.
    pub fn abandon(&mut self, ctx: &mut Ctx) {
        if !self.completed {
            ctx.shell.tell(ToResident::SetupFinished { complete: false });
        }
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, _text: &str) {
        match id {
            "next" => {
                if self.can_advance() {
                    self.forward(ctx);
                }
            }
            "skip" => {
                if self.can_skip() {
                    self.forward(ctx);
                }
            }
            "back" => self.index = self.index.saturating_sub(1),
            "escape" => {
                if self.can_cancel() {
                    self.abandon(ctx);
                    self.completed = true;
                    ctx.shell.close();
                }
            }
            "input_device" => {
                if let Some(choice) = Wizard::microphones(ctx).get(number as usize) {
                    let device = if choice.value.is_empty() {
                        Value::Null
                    } else {
                        json!(choice.value)
                    };
                    ctx.set(&[("input_device", device)]);
                }
            }
            "autostart" => ctx.set(&[("autostart", json!(number != 0))]),
            "permission.ask" => ctx.shell.tell(ToResident::AskPermission),
            "model" => {
                if let Some(row) = catalog::SPEECH.get(number as usize) {
                    if !self.download.downloading {
                        self.chosen = row.id.to_string();
                    }
                }
            }
            "download" => match self.download.press() {
                Pressed::Start => {
                    ctx.set(&[
                        ("stt_engine", json!("parakeet")),
                        ("stt_model", json!(self.chosen)),
                    ]);
                    ctx.shell.tell(ToResident::Download);
                }
                Pressed::Cancel => ctx.shell.tell(ToResident::CancelDownload),
                Pressed::Nothing => {}
            },
            "change_hotkey" => ctx.shell.tell(ToResident::Open {
                window: Window::Settings,
                pane: "hotkeys".into(),
            }),
            _ => {}
        }
    }

    pub fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        match message {
            ToWindow::Changed => ctx.reload(),
            ToWindow::Standing(standing) => {
                if standing.downloading.as_deref() == Some(SPEECH_MODEL) && !self.download.downloading {
                    self.download.started();
                }
                self.learn_the_grant(ctx.facts.permission.is_some() && !standing.permission_granted);
                ctx.standing = standing;
            }
            ToWindow::Download { what, done, total } if what == SPEECH_MODEL => {
                if !self.download.downloading {
                    self.download.started();
                }
                self.download.progress(done, total);
            }
            ToWindow::Downloaded {
                what,
                ok,
                cancelled,
                detail,
            } if what == SPEECH_MODEL => {
                if cancelled {
                    self.download.cancelled();
                } else {
                    self.download.finished(ok, &detail);
                    self.model_downloaded = ok || self.model_downloaded;
                }
            }
            ToWindow::Pill { text } => self.status = text,
            ToWindow::Recording { on } => self.dictating = on,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{SPEECH_DEFAULT_ID, SPEECH_FAST_ID};
    use crate::ctx::testing::{ctx, ctx_on, raw_config};
    use crate::download::{CANCELLED, CANCELLING, CANCEL_DOWNLOAD, DOWNLOAD, READY};
    use crate::view::testing::{action, find, words};
    use cadent::facts::{Os, Session};
    use cadent::link::Standing;

    fn at(ctx: &Ctx, step: Step) -> Wizard {
        let mut wizard = Wizard::new(ctx);
        let index = wizard.steps().iter().position(|s| *s == step).unwrap();
        wizard.jump(index);
        wizard
    }

    fn finish_download(wizard: &mut Wizard, ctx: &mut Ctx, ok: bool) {
        wizard.told(
            ctx,
            ToWindow::Downloaded {
                what: "speech model".into(),
                ok,
                cancelled: false,
                detail: "no route to host".into(),
            },
        );
    }

    #[test]
    fn the_pages_come_in_todays_order_and_permission_joins_only_where_a_grant_is_missing() {
        let (ctx, _) = ctx("wizard-steps");
        assert_eq!(
            Wizard::new(&ctx).steps(),
            vec![Step::Welcome, Step::Basics, Step::Model, Step::Hotkey, Step::Done]
        );
        let (mut mac, _) = ctx_on("wizard-mac", Os::Mac, Session::whole());
        assert!(!Wizard::new(&mac).steps().contains(&Step::Permission));
        mac.standing.permission_granted = false;
        assert_eq!(Wizard::new(&mac).steps()[2], Step::Permission);
    }

    #[test]
    fn each_page_is_titled_and_counted() {
        let (ctx, _) = ctx("wizard-titles");
        let mut wizard = Wizard::new(&ctx);
        let mut seen = Vec::new();
        for index in 0..wizard.steps().len() {
            wizard.jump(index);
            let frame = wizard.frame();
            assert_eq!(frame.dots, format!("Step {} of 5", index + 1));
            seen.push(frame.heading);
        }
        assert_eq!(
            seen,
            vec![
                "Welcome to Cadent",
                "Microphone & basics",
                "Speech model",
                "Your dictation hotkey",
                "Almost set up"
            ]
        );
    }

    #[test]
    fn the_welcome_says_what_cadent_does_and_that_nothing_leaves_the_pc() {
        let (ctx, _) = ctx("wizard-welcome");
        let wizard = Wizard::new(&ctx);
        assert!(words(&wizard.items(&ctx)).contains(WELCOME));
        let frame = wizard.frame();
        assert!(!frame.can_back && frame.can_next && !frame.can_skip);
        assert_eq!(frame.next_label, "Next");
    }

    #[test]
    fn the_basics_are_written_as_they_are_chosen() {
        let (mut ctx, log) = ctx("wizard-basics");
        let mut wizard = at(&ctx, Step::Basics);
        assert!(wizard.wants_meter());
        let items = wizard.items(&ctx);
        assert_eq!(find(&items, "autostart").title, "Start with Windows");
        assert_eq!(find(&items, "input_device").choices.len(), 3);
        wizard.act(&mut ctx, "input_device", 1, "");
        wizard.act(&mut ctx, "autostart", 1, "");
        assert_eq!(raw_config(&ctx)["input_device"], json!("Headset"));
        assert_eq!(raw_config(&ctx)["autostart"], json!(true));
        assert_eq!(log.borrow().told.len(), 2);
        wizard.act(&mut ctx, "next", 0, "");
        assert!(!wizard.wants_meter());
    }

    #[test]
    fn next_waits_for_a_model_and_skip_is_beside_it() {
        let (mut ctx, _) = ctx("wizard-gate");
        let mut wizard = at(&ctx, Step::Model);
        let frame = wizard.frame();
        assert!(!frame.can_next && frame.can_skip);
        let items = wizard.items(&ctx);
        assert!(words(&items).contains(MODEL_LEAD));
        assert!(words(&items).contains(SKIP_MODEL_HINT));
        assert_eq!(action(&items, "download").label, DOWNLOAD);
        wizard.act(&mut ctx, "next", 0, "");
        assert_eq!(wizard.step(), Step::Model, "Next does nothing without a model");
        wizard.act(&mut ctx, "skip", 0, "");
        assert_eq!(wizard.step(), Step::Hotkey, "Skip is not Next");
    }

    #[test]
    fn the_recommended_model_is_preselected_and_downloading_writes_the_choice() {
        let (mut ctx, log) = ctx("wizard-download");
        let mut wizard = at(&ctx, Step::Model);
        assert_eq!(find(&wizard.items(&ctx), "model").chosen(), SPEECH_DEFAULT_ID);
        wizard.act(&mut ctx, "model", 0, "");
        assert_eq!(find(&wizard.items(&ctx), "model").chosen(), SPEECH_FAST_ID);
        assert_eq!(
            ctx.config.stt_model, "distil-small.en",
            "choosing writes nothing yet"
        );
        wizard.act(&mut ctx, "download", 0, "");
        assert_eq!(raw_config(&ctx)["stt_model"], json!(SPEECH_FAST_ID));
        assert_eq!(log.borrow().told, vec![ToResident::Changed, ToResident::Download]);
        let frame = wizard.frame();
        assert!(!frame.can_skip && !frame.can_next);
        assert!(!wizard.can_cancel(), "Escape cannot bin a running download");
        wizard.act(&mut ctx, "model", 1, "");
        assert_eq!(
            find(&wizard.items(&ctx), "model").chosen(),
            SPEECH_FAST_ID,
            "the choice is fixed while it downloads"
        );
    }

    #[test]
    fn a_download_shows_its_progress_and_can_be_cancelled_back_to_the_start() {
        let (mut ctx, log) = ctx("wizard-cancel");
        let mut wizard = at(&ctx, Step::Model);
        wizard.act(&mut ctx, "download", 0, "");
        wizard.told(
            &mut ctx,
            ToWindow::Download {
                what: "speech model".into(),
                done: 200_000_000,
                total: 475_000_000,
            },
        );
        let items = wizard.items(&ctx);
        assert!(words(&items).contains("Downloading… 200 MB of 475 MB"));
        assert_eq!(action(&items, "download").label, CANCEL_DOWNLOAD);
        assert!(!words(&items).contains(SKIP_MODEL_HINT));
        wizard.act(&mut ctx, "escape", 0, "");
        assert!(!log.borrow().closed);
        wizard.act(&mut ctx, "download", 0, "");
        assert_eq!(log.borrow().told.last(), Some(&ToResident::CancelDownload));
        assert!(words(&wizard.items(&ctx)).contains(CANCELLING));
        wizard.told(
            &mut ctx,
            ToWindow::Downloaded {
                what: "speech model".into(),
                ok: false,
                cancelled: true,
                detail: String::new(),
            },
        );
        let items = wizard.items(&ctx);
        assert!(words(&items).contains(CANCELLED));
        assert!(words(&items).contains(SKIP_MODEL_HINT));
        let frame = wizard.frame();
        assert!(!frame.can_next && frame.can_skip);
    }

    #[test]
    fn a_finished_download_opens_next_and_a_failed_one_does_not() {
        let (mut ctx, _) = ctx("wizard-finish");
        let mut wizard = at(&ctx, Step::Model);
        wizard.act(&mut ctx, "download", 0, "");
        finish_download(&mut wizard, &mut ctx, false);
        assert!(words(&wizard.items(&ctx)).contains("Download failed: no route to host"));
        assert!(!wizard.frame().can_next);
        wizard.act(&mut ctx, "download", 0, "");
        finish_download(&mut wizard, &mut ctx, true);
        assert!(words(&wizard.items(&ctx)).contains(READY));
        assert!(wizard.frame().can_next);
        wizard.act(&mut ctx, "next", 0, "");
        assert_eq!(wizard.step(), Step::Hotkey);
    }

    #[test]
    fn a_model_already_on_disk_needs_no_download() {
        let (ctx, _) = ctx("wizard-installed");
        let file = ctx
            .data_dir
            .join(cadent::models::SPEECH_SUBDIR)
            .join(cadent::models::SPEECH_FAST.file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"x").unwrap();
        let wizard = at(&ctx, Step::Model);
        assert!(wizard.frame().can_next);
        let items = wizard.items(&ctx);
        assert!(words(&items).contains(ALREADY_INSTALLED));
        assert!(!words(&items).contains(SKIP_MODEL_HINT));
    }

    #[test]
    fn the_hotkey_page_names_the_chord_and_mirrors_the_pill() {
        let (mut ctx, log) = ctx("wizard-hotkey");
        let mut wizard = at(&ctx, Step::Hotkey);
        assert!(words(&wizard.items(&ctx))
            .contains("Hold Ctrl+Win, say something, then let go. Cadent types it wherever your cursor is."));
        assert_eq!(wizard.frame().status, "");
        wizard.told(
            &mut ctx,
            ToWindow::Pill {
                text: "Recording".into(),
            },
        );
        assert_eq!(wizard.frame().status, "Recording");
        wizard.told(
            &mut ctx,
            ToWindow::Pill {
                text: "Inserted 3 words".into(),
            },
        );
        assert_eq!(wizard.frame().status, "Inserted 3 words");
        wizard.act(&mut ctx, "change_hotkey", 0, "");
        assert_eq!(
            log.borrow().told,
            vec![ToResident::Open {
                window: Window::Settings,
                pane: "hotkeys".into()
            }]
        );
        wizard.jump(0);
        assert_eq!(wizard.frame().status, "", "the status belongs to the hotkey page");
    }

    #[test]
    fn finishing_with_a_model_completes_setup() {
        let (mut ctx, log) = ctx("wizard-complete");
        let mut wizard = at(&ctx, Step::Model);
        wizard.act(&mut ctx, "download", 0, "");
        finish_download(&mut wizard, &mut ctx, true);
        wizard.act(&mut ctx, "next", 0, "");
        wizard.act(&mut ctx, "next", 0, "");
        let frame = wizard.frame();
        assert_eq!(
            (frame.heading.as_str(), frame.next_label),
            ("You're set up", "Finish")
        );
        let said = words(&wizard.items(&ctx));
        assert!(said.contains("Microphone: System default"));
        assert!(said.contains("Speech model: Fast and accurate — Parakeet v2"));
        assert!(said.contains("Hotkey: hold Ctrl+Win and speak."));
        assert!(!said.contains(NO_MODEL_YET));
        wizard.act(&mut ctx, "next", 0, "");
        assert!(wizard.completed());
        assert_eq!(
            log.borrow().told.last(),
            Some(&ToResident::SetupFinished { complete: true })
        );
        assert!(log.borrow().closed);
        wizard.abandon(&mut ctx);
        assert_eq!(
            log.borrow()
                .told
                .iter()
                .filter(|m| matches!(m, ToResident::SetupFinished { .. }))
                .count(),
            1,
            "a finished wizard is not also abandoned"
        );
    }

    #[test]
    fn finishing_after_a_skip_is_not_completing() {
        let (mut ctx, log) = ctx("wizard-skipped");
        let mut wizard = at(&ctx, Step::Model);
        wizard.act(&mut ctx, "skip", 0, "");
        wizard.act(&mut ctx, "skip", 0, "");
        let frame = wizard.frame();
        assert_eq!(frame.heading, SKIPPED_TITLE);
        let said = words(&wizard.items(&ctx));
        assert!(said.contains("Speech model: none yet"));
        assert!(said.contains(NO_MODEL_YET));
        wizard.act(&mut ctx, "next", 0, "");
        assert!(!wizard.completed());
        assert_eq!(
            log.borrow().told.last(),
            Some(&ToResident::SetupFinished { complete: false })
        );
    }

    #[test]
    fn escape_or_the_close_button_leaves_setup_unfinished() {
        let (mut ctx, log) = ctx("wizard-escape");
        let mut wizard = at(&ctx, Step::Basics);
        wizard.act(&mut ctx, "escape", 0, "");
        assert!(log.borrow().closed);
        assert_eq!(
            log.borrow().told,
            vec![ToResident::SetupFinished { complete: false }]
        );
        let (mut ctx, log) = ctx_on("wizard-closed", Os::Windows, Session::whole());
        let mut wizard = at(&ctx, Step::Hotkey);
        wizard.abandon(&mut ctx);
        assert_eq!(
            log.borrow().told,
            vec![ToResident::SetupFinished { complete: false }]
        );
    }

    #[test]
    fn a_page_is_announced_as_it_turns_and_the_test_dictation_as_it_goes() {
        use crate::announce::Announcer;
        let (mut ctx, _) = ctx("wizard-alerts");
        let mut wizard = Wizard::new(&ctx);
        let mut announcer = Announcer::default();
        assert_eq!(announcer.hear(wizard.alerts(&ctx), None), None);
        wizard.act(&mut ctx, "next", 0, "");
        let said = announcer.hear(wizard.alerts(&ctx), None).unwrap();
        assert!(
            said.starts_with("Step 2 of ") && said.ends_with(" — Microphone & basics"),
            "{said}"
        );
        let mut wizard = at(&ctx, Step::Hotkey);
        let mut announcer = Announcer::default();
        announcer.hear(wizard.alerts(&ctx), None);
        wizard.told(
            &mut ctx,
            ToWindow::Pill {
                text: "Recording".into(),
            },
        );
        assert_eq!(
            announcer.hear(wizard.alerts(&ctx), None).as_deref(),
            Some("Recording")
        );
    }

    #[test]
    fn back_goes_back_and_stops_at_the_first_page() {
        let (mut ctx, _) = ctx("wizard-back");
        let mut wizard = at(&ctx, Step::Basics);
        assert!(wizard.frame().can_back);
        wizard.act(&mut ctx, "back", 0, "");
        wizard.act(&mut ctx, "back", 0, "");
        assert_eq!(wizard.step(), Step::Welcome);
    }

    #[test]
    fn the_permission_page_uses_the_platforms_words_and_follows_the_grant() {
        let (mut ctx, log) = ctx_on("wizard-permission", Os::Mac, Session::whole());
        ctx.standing.permission_granted = false;
        let mut wizard = at(&ctx, Step::Permission);
        let items = wizard.items(&ctx);
        let said = words(&items);
        assert!(said.contains("macOS only lets Cadent type into other apps once you grant it Accessibility."));
        assert!(said.contains("Waiting for the permission"));
        assert_eq!(action(&items, "permission.ask").label, "Open System Settings");
        wizard.act(&mut ctx, "permission.ask", 0, "");
        assert_eq!(log.borrow().told, vec![ToResident::AskPermission]);
        wizard.told(
            &mut ctx,
            ToWindow::Standing(Standing {
                permission_granted: true,
                ..Standing::default()
            }),
        );
        assert!(words(&wizard.items(&ctx)).contains("Accessibility is granted — Cadent can type for you."));
        assert_eq!(
            wizard.step(),
            Step::Permission,
            "the page stays once it was needed"
        );
    }

    #[test]
    fn a_grant_found_missing_after_the_wizard_opened_still_gets_its_page() {
        let (mut ctx, _) = ctx_on("wizard-late-grant", Os::Mac, Session::whole());
        ctx.standing.permission_granted = true;
        let mut wizard = Wizard::new(&ctx);
        assert!(!wizard.steps().contains(&Step::Permission));
        let missing = || ToWindow::Standing(Standing::default());
        wizard.told(&mut ctx, missing());
        assert_eq!(wizard.steps()[2], Step::Permission);
        assert_eq!(wizard.step(), Step::Welcome);

        ctx.standing.permission_granted = true;
        let mut further = Wizard::new(&ctx);
        further.jump(2);
        assert_eq!(further.step(), Step::Model);
        further.told(&mut ctx, missing());
        assert_eq!(further.step(), Step::Model, "the reader is not moved");
        assert!(further.steps().contains(&Step::Permission));

        let (mut windows, _) = ctx_on("wizard-late-grant-windows", Os::Windows, Session::whole());
        let mut none = Wizard::new(&windows);
        none.told(&mut windows, missing());
        assert!(!none.steps().contains(&Step::Permission), "no grant, no page");
    }

    #[test]
    fn a_reduced_session_says_so_on_the_last_page() {
        let session = Session {
            tier: Tier::Reduced,
            hotkey_available: true,
            paste_available: true,
            desktop_name: Some("GNOME".into()),
            names_focused_app: false,
            tray_available: true,
        };
        let (ctx, _) = ctx_on("wizard-reduced", Os::Linux, session);
        let wizard = at(&ctx, Step::Done);
        let said = words(&wizard.items(&ctx));
        assert!(said.contains("Wayland session on GNOME — Reduced support"));
        assert!(said.contains("Hotkey: hold Ctrl+Super+Space and speak."));
    }

    #[test]
    fn a_download_begun_before_the_wizard_opened_is_found_running() {
        let (mut ctx, _) = ctx("wizard-adopt");
        ctx.standing.downloading = Some("speech model".into());
        let wizard = at(&ctx, Step::Model);
        assert_eq!(action(&wizard.items(&ctx), "download").label, CANCEL_DOWNLOAD);
    }
}
