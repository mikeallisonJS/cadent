//! TEXT ▸ App overrides.
//!
//! The pane is `app_overrides`: flat, complete, and the only place where how
//! Cadent inserts text into one app is explained. The rules Cadent ships are
//! the answer to "why does dictation paste into my terminal?", so they are
//! listed like any other. Rows sort by name on screen and keep their order
//! in the file, where order means nothing: the first match wins and the pane
//! never writes two rules for one app.

use crate::ctx::Ctx;
use crate::view::{self, counted, row, Action, Choice, Item, Page, TableRow};
use cadent::config::{self, AppOverride};
use cadent::facts::{self, AppSource, Os};
use cadent::history::History;
use serde_json::Value;

pub const LEAD: &str = "How Cadent inserts text into each app. Overrides Cadent ships, ones it learned, and ones you wrote all look alike here.";
pub const LEARNED_NOTE: &str = "Added automatically after typing failed in this app.";
pub const EMPTY_STATE: &str =
    "No app overrides. Cadent types into every app, and adds one automatically if typing fails.";

/// macOS pastes by default and never learns a rule by itself (ADR 0001), so
/// today's sentence, which is Windows', is not true there.
pub const MAC_EMPTY_STATE: &str = "No app overrides. Cadent pastes into every app.";

fn empty_state(os: Os) -> &'static str {
    if os == Os::Mac {
        MAC_EMPTY_STATE
    } else {
        EMPTY_STATE
    }
}
pub const NOTEPAD_SETTLE_NOTE: &str = "A cold Notepad can take over 150 ms to process a paste; restoring the clipboard before then pastes the wrong thing.";
pub const SESSION_NOTE: &str = "Overrides and auto-learn don't apply in this session.";
pub const NOTIFY_NOTE: &str = "Nothing is inserted into this app. The transcript still lands in History.";

pub fn strategies() -> Vec<Choice> {
    vec![
        Choice::plain("type", "Type it"),
        Choice::plain("clipboard", "Paste it"),
        Choice::plain("notify-only", "Don't insert"),
    ]
}

/// The strategy as the pane offers it: `clipboard-no-restore` is "paste it"
/// with putting the clipboard back switched off.
pub fn base_strategy(rule: &AppOverride) -> &str {
    if rule.strategy == "clipboard-no-restore" {
        "clipboard"
    } else {
        &rule.strategy
    }
}

pub fn strategy_label(strategy: &str) -> String {
    match config::canonical_strategy(strategy) {
        "type" => "Type it".into(),
        "clipboard" | "clipboard-no-restore" => "Paste it".into(),
        "notify-only" => "Don't insert".into(),
        other => other.to_string(),
    }
}

fn recognised(part: &str) -> bool {
    matches!(
        part,
        "ctrl" | "shift" | "alt" | "option" | "cmd" | "win" | "super" | "space"
    ) || (part.chars().count() == 1 && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

/// What to say about a paste shortcut some of which Cadent cannot send, or
/// nothing when all of it is understood.
pub fn chord_warning(chord: &str, platform_default: &str) -> Option<String> {
    let lowered = chord.to_lowercase();
    let parts: Vec<&str> = lowered
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let unknown: Vec<&str> = parts.iter().copied().filter(|part| !recognised(part)).collect();
    if unknown.is_empty() {
        return None;
    }
    let known: Vec<&str> = parts.iter().copied().filter(|part| recognised(part)).collect();
    let sent = if known.is_empty() {
        platform_default.to_string()
    } else {
        known.join("+")
    };
    Some(format!(
        "Cadent doesn't recognise {} — it will send {sent}.",
        unknown.join(", ")
    ))
}

#[derive(Debug, Default)]
pub struct Overrides {
    /// The selected rule, by the app it is for.
    selected: Option<String>,
    /// What is typed in the "Add app" box.
    draft: String,
    /// Running apps as `(name, identity)`, as the resident process listed them.
    pub apps: Vec<(String, String)>,
    undo: Option<(String, AppOverride)>,
    /// The app an "Add" was asked for that already has a rule.
    flashed: Option<String>,
}

fn write(ctx: &mut Ctx, rules: &[AppOverride]) {
    ctx.set(&[(
        "app_overrides",
        Value::Array(rules.iter().map(AppOverride::to_raw).collect()),
    )]);
}

fn shipped(os: Os) -> Vec<AppOverride> {
    if os == Os::Windows {
        config::windows_default_overrides()
    } else {
        Vec::new()
    }
}

impl Overrides {
    fn sorted(ctx: &Ctx) -> Vec<AppOverride> {
        let mut rules = ctx.config.app_overrides.clone();
        rules.sort_by_key(|rule| rule.process.to_lowercase());
        rules
    }

    /// What an app is called on screen: its running name where the OS gives
    /// identities that are not names, and the identity itself otherwise.
    fn display(&self, ctx: &Ctx, identity: &str) -> String {
        if ctx.facts.app_source == AppSource::RunningApps {
            if let Some((name, _)) = self.apps.iter().find(|(_, id)| id.eq_ignore_ascii_case(identity)) {
                return name.clone();
            }
        }
        identity.to_string()
    }

    fn current(&self, ctx: &Ctx) -> Option<AppOverride> {
        let rules = Overrides::sorted(ctx);
        match &self.selected {
            Some(process) => rules.into_iter().find(|rule| &rule.process == process),
            None => rules.into_iter().next(),
        }
    }

    /// What the "Add app" box offers: on Windows the apps dictated into, then
    /// what is running; elsewhere the running apps by name.
    fn suggestions(&self, ctx: &Ctx) -> Vec<Choice> {
        let mut offered: Vec<Choice> = Vec::new();
        if ctx.facts.app_source == AppSource::HistoryThenProcesses {
            if let Ok(history) = History::open(&ctx.history_path()) {
                for name in history.app_names() {
                    offered.push(Choice::plain(&name.to_lowercase(), &name));
                }
            }
            for (name, identity) in &self.apps {
                if !offered.iter().any(|choice| &choice.value == identity) {
                    offered.push(Choice::plain(identity, name));
                }
            }
        } else {
            for (name, identity) in &self.apps {
                offered.push(Choice::plain(identity, &format!("{name} — {identity}")));
            }
        }
        offered.truncate(200);
        offered
    }

    pub fn build(&self, ctx: &Ctx) -> Vec<Item> {
        let facts = &ctx.facts;
        let mut page = Page::new();
        page.add(view::title("App overrides"));
        page.add(view::text(LEAD, ""));
        page.maybe(!facts.per_app_overrides, view::text(SESSION_NOTE, "hint"));
        page.maybe(
            facts.paste_note.is_some(),
            view::text(facts.paste_note.unwrap_or(""), "hint"),
        );
        let rules = Overrides::sorted(ctx);
        let current = self.current(ctx);
        let selected = current
            .as_ref()
            .and_then(|rule| rules.iter().position(|other| other.process == rule.process));
        page.add(view::table(
            "apps",
            "App overrides",
            &[("App", 0.5), ("Strategy", 0.3), ("", 0.2)],
            rules
                .iter()
                .map(|rule| TableRow {
                    id: rule.process.clone(),
                    cells: vec![
                        self.display(ctx, &rule.process),
                        strategy_label(base_strategy(rule)),
                        if rule.learned {
                            "learned".into()
                        } else {
                            String::new()
                        },
                    ],
                })
                .collect(),
            selected,
            7,
        ));
        page.maybe(rules.is_empty(), view::text(empty_state(facts.os), "hint"));
        let undo_text = self.undo.as_ref().map(|(text, _)| text.as_str()).unwrap_or("");
        page.maybe(
            self.undo.is_some(),
            view::notice(undo_text, "", vec![Action::link("undo", "Undo")]),
        );
        let flashed = self.flashed.clone().unwrap_or_default();
        page.maybe(
            self.flashed.is_some(),
            view::text(&format!("{flashed} already has an override."), "plain"),
        );
        let rule = current.clone().unwrap_or_else(|| AppOverride::new("", "type"));
        let strategy = base_strategy(&rule).to_string();
        let shown = current.is_some();
        let (types, pastes) = (shown && strategy == "type", shown && strategy == "clipboard");
        page.card(vec![(
            shown,
            row("strategy", "Strategy")
                .desc(&format!(
                    "How Cadent inserts text into {}",
                    self.display(ctx, &rule.process)
                ))
                .combo(strategies(), &strategy),
        )]);
        page.card(vec![
            (
                types,
                row("chunk_size", "Send in chunks of")
                    .desc("Some apps drop very large synthetic input")
                    .spin(rule.chunk_size as i32, 0, 4096, 1, " characters")
                    .special("Whole utterance"),
            ),
            (
                types,
                row("chunk_delay_ms", "Delay between chunks").spin(
                    rule.chunk_delay_ms as i32,
                    0,
                    500,
                    1,
                    " ms",
                ),
            ),
            (
                pastes,
                row("paste_chord", "Paste shortcut")
                    .desc("The shortcut this app uses to paste — e.g. ctrl+shift+v")
                    .line(&rule.paste_chord, facts.paste_chord),
            ),
            (
                pastes,
                row("settle_delay_ms", "Wait before restoring the clipboard").spin(
                    rule.settle_delay_ms as i32,
                    0,
                    5000,
                    50,
                    " ms",
                ),
            ),
            (
                pastes,
                row("restore_clipboard", "Put my clipboard back afterwards")
                    .check(rule.effective_restore_clipboard()),
            ),
        ]);
        let warning = pastes
            .then(|| chord_warning(&rule.paste_chord, facts.paste_chord))
            .flatten();
        page.maybe(
            warning.is_some(),
            view::text(warning.as_deref().unwrap_or(""), "warning"),
        );
        page.maybe(
            pastes && rule.process == "notepad.exe",
            view::text(NOTEPAD_SETTLE_NOTE, "hint"),
        );
        page.maybe(
            shown && strategy == "notify-only",
            view::text(NOTIFY_NOTE, "hint"),
        );
        page.maybe(shown && rule.learned, view::text(LEARNED_NOTE, "hint"));
        page.add(view::pick(
            "add",
            "Add app",
            &self.draft,
            facts.app_identity_placeholder,
            self.suggestions(ctx),
            "Running apps",
            vec![
                Action::new("add.go", "Add app"),
                Action::new("remove", "Remove").kind("danger").enabled(shown),
                Action::stretch(),
            ],
        ));
        page.add(view::buttons(vec![
            Action::text(&counted(rules.len(), "app override")),
            Action::stretch(),
            Action::link("restore", "Restore built-in overrides"),
            Action::link("config.open", "Open config.json"),
        ]));
        page.items
    }

    /// Change the selected rule and write the whole list.
    fn edit(&mut self, ctx: &mut Ctx, change: impl FnOnce(&mut AppOverride)) {
        let Some(current) = self.current(ctx) else {
            return;
        };
        let mut rules = ctx.config.app_overrides.clone();
        if let Some(rule) = rules.iter_mut().find(|rule| rule.process == current.process) {
            let before = rule.clone();
            change(rule);
            if *rule != before {
                write(ctx, &rules);
            }
        }
    }

    fn add(&mut self, ctx: &mut Ctx) {
        let process = self.draft.trim().to_lowercase();
        if process.is_empty() {
            return;
        }
        self.flashed = None;
        if let Some(existing) = ctx
            .config
            .app_overrides
            .iter()
            .find(|rule| rule.process.to_lowercase() == process)
        {
            self.selected = Some(existing.process.clone());
            self.flashed = Some(self.display(ctx, &existing.process));
            return;
        }
        let mut rules = ctx.config.app_overrides.clone();
        rules.push(AppOverride::new(&process, "clipboard"));
        write(ctx, &rules);
        self.selected = Some(process);
        self.draft.clear();
    }

    fn remove(&mut self, ctx: &mut Ctx) {
        let Some(current) = self.current(ctx) else {
            return;
        };
        let rules: Vec<AppOverride> = ctx
            .config
            .app_overrides
            .iter()
            .filter(|rule| rule.process != current.process)
            .cloned()
            .collect();
        write(ctx, &rules);
        self.selected = None;
        let message = if current.learned {
            format!(
                "Removed {} — Cadent will try typing there again, and may re-learn it.",
                current.process
            )
        } else if let Some(reason) = facts::default_override_reason(ctx.facts.os, &current.process) {
            format!("Removed {} — {reason}", current.process)
        } else {
            format!("Removed {}.", current.process)
        };
        self.undo = Some((message, current));
    }

    /// What is on offer to undo, and the app that was found to have a rule
    /// already, each in the words the page shows.
    pub fn alerts(&self) -> (String, String) {
        (
            self.undo
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default(),
            self.flashed
                .as_ref()
                .map(|app| format!("{app} already has an override."))
                .unwrap_or_default(),
        )
    }

    pub fn undo(&mut self, ctx: &mut Ctx) {
        if let Some((_, rule)) = self.undo.take() {
            let mut rules = ctx.config.app_overrides.clone();
            self.selected = Some(rule.process.clone());
            rules.push(rule);
            write(ctx, &rules);
        }
    }

    /// Select an app's rule: where the "learned" notification leads.
    pub fn select(&mut self, process: &str) {
        self.selected = Some(process.to_string());
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) -> bool {
        match id {
            "apps" => {
                self.selected = Overrides::sorted(ctx)
                    .get(number as usize)
                    .map(|rule| rule.process.clone());
                self.flashed = None;
            }
            "apps.open" | "apps.sort" => {}
            "apps.remove" | "remove" => self.remove(ctx),
            "undo" => self.undo(ctx),
            "strategy" => {
                if let Some(chosen) = strategies().get(number as usize) {
                    let chosen = chosen.value.clone();
                    self.edit(ctx, |rule| {
                        if chosen != rule.strategy && chosen != base_strategy(rule) {
                            rule.strategy = chosen;
                        }
                    });
                }
            }
            "chunk_size" => self.edit(ctx, |rule| rule.chunk_size = number.max(0) as usize),
            "chunk_delay_ms" => self.edit(ctx, |rule| rule.chunk_delay_ms = number.max(0) as u64),
            "settle_delay_ms" => self.edit(ctx, |rule| rule.settle_delay_ms = number.max(0) as u64),
            "paste_chord" => {
                let chord = text.trim().to_string();
                self.edit(ctx, |rule| rule.paste_chord = chord);
            }
            "restore_clipboard" => self.edit(ctx, |rule| {
                if base_strategy(rule) == "clipboard" {
                    rule.restore_clipboard = number != 0;
                    if number != 0 {
                        rule.strategy = "clipboard".into();
                    }
                }
            }),
            "add" => {
                self.draft = text.to_string();
                if number == 1 {
                    self.add(ctx);
                }
            }
            "add.pick" => {
                if let Some(choice) = self.suggestions(ctx).get(number as usize) {
                    self.draft = choice.value.clone();
                }
            }
            "add.go" => self.add(ctx),
            "restore" => {
                let mut rules = ctx.config.app_overrides.clone();
                let missing: Vec<AppOverride> = shipped(ctx.facts.os)
                    .into_iter()
                    .filter(|rule| {
                        !rules
                            .iter()
                            .any(|have| have.process.eq_ignore_ascii_case(&rule.process))
                    })
                    .collect();
                if !missing.is_empty() {
                    rules.extend(missing);
                    write(ctx, &rules);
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
    use crate::ctx::testing::{ctx, ctx_on, raw_config};
    use crate::view::testing::{action, find, has, words};
    use cadent::facts::Session;
    use cadent::platform::Tier;
    use serde_json::json;

    fn apps(items: &[Item]) -> Vec<String> {
        find(items, "apps")
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect()
    }

    fn stored(ctx: &Ctx, process: &str) -> Value {
        raw_config(ctx)["app_overrides"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["process"] == json!(process))
            .cloned()
            .unwrap_or(Value::Null)
    }

    #[test]
    fn the_shipped_rules_are_listed_by_name_like_any_other() {
        let (ctx, _) = ctx("overrides-list");
        let items = Overrides::default().build(&ctx);
        let listed = apps(&items);
        assert_eq!(listed.len(), 9);
        assert_eq!(listed[0], "alacritty.exe");
        assert!(listed.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(find(&items, "apps").rows[0].cells[1], "Paste it");
        let said = words(&items);
        assert!(said.contains(LEAD));
        assert!(said.contains("9 app overrides"));
        assert!(said.contains("Restore built-in overrides") && said.contains("Open config.json"));
        assert!(!said.contains(SESSION_NOTE));
    }

    #[test]
    fn the_detail_shows_only_the_knobs_the_strategy_uses() {
        let (mut ctx, _) = ctx("overrides-detail");
        let mut pane = Overrides::default();
        pane.select("windowsterminal.exe");
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "strategy").chosen(), "clipboard");
        assert_eq!(find(&items, "paste_chord").value, "ctrl+shift+v");
        assert_eq!(find(&items, "paste_chord").placeholder, "ctrl+v");
        assert!(find(&items, "restore_clipboard").checked);
        assert!(!has(&items, "chunk_size"));
        pane.act(&mut ctx, "strategy", 0, "");
        let items = pane.build(&ctx);
        assert_eq!(stored(&ctx, "windowsterminal.exe")["strategy"], json!("type"));
        assert!(has(&items, "chunk_size") && has(&items, "chunk_delay_ms"));
        assert!(!has(&items, "paste_chord"));
        assert_eq!(find(&items, "chunk_size").special, "Whole utterance");
        pane.act(&mut ctx, "strategy", 2, "");
        let items = pane.build(&ctx);
        assert!(words(&items).contains(NOTIFY_NOTE));
        assert!(!has(&items, "chunk_size") && !has(&items, "paste_chord"));
    }

    #[test]
    fn every_knob_is_written_into_that_apps_rule_and_no_other() {
        let (mut ctx, log) = ctx("overrides-knobs");
        let mut pane = Overrides::default();
        pane.select("mstsc.exe");
        pane.act(&mut ctx, "paste_chord", 0, " ctrl+shift+v ");
        pane.act(&mut ctx, "settle_delay_ms", 400, "");
        pane.act(&mut ctx, "restore_clipboard", 0, "");
        let rule = stored(&ctx, "mstsc.exe");
        assert_eq!(rule["paste_chord"], json!("ctrl+shift+v"));
        assert_eq!(rule["settle_delay_ms"], json!(400));
        assert_eq!(rule["restore_clipboard"], json!(false));
        assert_eq!(stored(&ctx, "notepad.exe")["settle_delay_ms"], json!(500));
        assert_eq!(log.borrow().told.len(), 3);
        pane.act(&mut ctx, "settle_delay_ms", 400, "");
        assert_eq!(log.borrow().told.len(), 3, "the same value again writes nothing");
        pane.act(&mut ctx, "strategy", 0, "");
        pane.act(&mut ctx, "chunk_size", 64, "");
        pane.act(&mut ctx, "chunk_delay_ms", 20, "");
        let rule = stored(&ctx, "mstsc.exe");
        assert_eq!(
            (rule["chunk_size"].clone(), rule["chunk_delay_ms"].clone()),
            (json!(64), json!(20))
        );
    }

    #[test]
    fn paste_without_restore_reads_as_paste_with_the_box_unticked() {
        let (mut ctx, _) = ctx("overrides-norestore");
        let mut rules = ctx.config.app_overrides.clone();
        rules.push(AppOverride::new("legacy.exe", "clipboard-no-restore"));
        write(&mut ctx, &rules);
        let mut pane = Overrides::default();
        pane.select("legacy.exe");
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "strategy").chosen(), "clipboard");
        assert!(!find(&items, "restore_clipboard").checked);
        pane.act(&mut ctx, "strategy", 1, "");
        assert_eq!(
            stored(&ctx, "legacy.exe")["strategy"],
            json!("clipboard-no-restore"),
            "choosing what is already shown rewrites nothing"
        );
        pane.act(&mut ctx, "restore_clipboard", 1, "");
        assert_eq!(stored(&ctx, "legacy.exe")["strategy"], json!("clipboard"));
        assert!(find(&pane.build(&ctx), "restore_clipboard").checked);
    }

    #[test]
    fn an_added_app_pastes_and_is_selected_and_its_name_is_lowered() {
        let (mut ctx, _) = ctx("overrides-add");
        let mut pane = Overrides::default();
        pane.act(&mut ctx, "add", 0, "  Slack.EXE ");
        pane.act(&mut ctx, "add.go", 0, "");
        assert_eq!(stored(&ctx, "slack.exe")["strategy"], json!("clipboard"));
        assert_eq!(stored(&ctx, "slack.exe")["learned"], json!(false));
        let items = pane.build(&ctx);
        assert_eq!(
            find(&items, "apps").rows[find(&items, "apps").step as usize].id,
            "slack.exe"
        );
        assert_eq!(find(&items, "add").value, "");
        assert!(words(&items).contains("10 app overrides"));
    }

    #[test]
    fn adding_an_app_that_has_a_rule_selects_it_and_says_so() {
        let (mut ctx, log) = ctx("overrides-dup");
        let mut pane = Overrides::default();
        pane.act(&mut ctx, "add", 1, "NOTEPAD.EXE");
        assert!(log.borrow().told.is_empty());
        let items = pane.build(&ctx);
        assert!(words(&items).contains("notepad.exe already has an override."));
        assert_eq!(
            find(&items, "apps").rows[find(&items, "apps").step as usize].id,
            "notepad.exe"
        );
        assert!(words(&items).contains(NOTEPAD_SETTLE_NOTE));
        assert_eq!(apps(&items).len(), 9);
    }

    #[test]
    fn a_blank_box_adds_nothing() {
        let (mut ctx, log) = ctx("overrides-blank");
        let mut pane = Overrides::default();
        pane.act(&mut ctx, "add", 1, "   ");
        assert!(log.borrow().told.is_empty());
    }

    #[test]
    fn removing_says_what_it_costs_and_can_be_undone() {
        let (mut ctx, _) = ctx("overrides-remove");
        let mut rules = ctx.config.app_overrides.clone();
        rules.push(AppOverride {
            learned: true,
            ..AppOverride::new("game.exe", "clipboard")
        });
        rules.push(AppOverride::new("mine.exe", "type"));
        write(&mut ctx, &rules);
        let mut pane = Overrides::default();
        for (process, message) in [
            (
                "game.exe",
                "Removed game.exe — Cadent will try typing there again, and may re-learn it.",
            ),
            (
                "wt.exe",
                "Removed wt.exe — Cadent ships this rule because terminals don't bind Ctrl+V.",
            ),
            ("mine.exe", "Removed mine.exe."),
        ] {
            pane.select(process);
            pane.act(&mut ctx, "remove", 0, "");
            assert_eq!(stored(&ctx, process), Value::Null);
            assert!(words(&pane.build(&ctx)).contains(message), "{process}");
        }
        pane.act(&mut ctx, "undo", 0, "");
        assert_eq!(stored(&ctx, "mine.exe")["strategy"], json!("type"));
        assert!(!words(&pane.build(&ctx)).contains("Removed"));
    }

    #[test]
    fn a_learned_rule_says_how_it_came_about() {
        let (mut ctx, _) = ctx("overrides-learned");
        let mut rules = ctx.config.app_overrides.clone();
        rules.push(AppOverride {
            learned: true,
            ..AppOverride::new("game.exe", "clipboard")
        });
        write(&mut ctx, &rules);
        let mut pane = Overrides::default();
        pane.select("game.exe");
        let items = pane.build(&ctx);
        assert!(words(&items).contains(LEARNED_NOTE));
        let row = find(&items, "apps")
            .rows
            .iter()
            .find(|row| row.id == "game.exe")
            .unwrap();
        assert_eq!(row.cells[2], "learned");
    }

    #[test]
    fn restoring_the_built_in_rules_adds_only_the_missing_ones() {
        let (mut ctx, _) = ctx("overrides-restore");
        let mut pane = Overrides::default();
        pane.select("notepad.exe");
        pane.act(&mut ctx, "settle_delay_ms", 900, "");
        pane.select("wt.exe");
        pane.act(&mut ctx, "remove", 0, "");
        pane.act(&mut ctx, "restore", 0, "");
        assert_eq!(stored(&ctx, "wt.exe")["paste_chord"], json!("ctrl+shift+v"));
        assert_eq!(stored(&ctx, "notepad.exe")["settle_delay_ms"], json!(900));
        assert_eq!(apps(&pane.build(&ctx)).len(), 9);
    }

    #[test]
    fn a_paste_shortcut_cadent_cannot_send_is_warned_about_and_still_written() {
        assert_eq!(chord_warning("ctrl+shift+v", "ctrl+v"), None);
        assert_eq!(chord_warning("", "ctrl+v"), None);
        assert_eq!(
            chord_warning("ctrl+insert", "ctrl+v").unwrap(),
            "Cadent doesn't recognise insert — it will send ctrl."
        );
        assert_eq!(
            chord_warning("hyper+paste", "cmd+v").unwrap(),
            "Cadent doesn't recognise hyper, paste — it will send cmd+v."
        );
        let (mut ctx, _) = ctx("overrides-chord");
        let mut pane = Overrides::default();
        pane.select("mstsc.exe");
        pane.act(&mut ctx, "paste_chord", 0, "ctrl+insert");
        assert_eq!(stored(&ctx, "mstsc.exe")["paste_chord"], json!("ctrl+insert"));
        assert!(words(&pane.build(&ctx)).contains("Cadent doesn't recognise insert"));
    }

    #[test]
    fn with_no_rules_the_page_says_what_happens_instead() {
        let (mut ctx, _) = ctx("overrides-empty");
        write(&mut ctx, &[]);
        let pane = Overrides::default();
        let items = pane.build(&ctx);
        assert!(words(&items).contains(EMPTY_STATE));
        assert!(!has(&items, "strategy"));
        assert!(!action(&items, "remove").enabled);
        assert!(words(&items).contains("0 app overrides"));
    }

    #[test]
    fn on_windows_the_box_offers_apps_from_history_then_what_is_running() {
        let (ctx, _) = ctx("overrides-suggest");
        let history = History::open(&ctx.history_path()).unwrap();
        history.add("hello", 1.0, "Code.exe", "raw").unwrap();
        let pane = Overrides {
            apps: vec![
                ("code.exe".into(), "code.exe".into()),
                ("Slack.exe".into(), "slack.exe".into()),
            ],
            ..Overrides::default()
        };
        let items = pane.build(&ctx);
        let offered: Vec<&str> = find(&items, "add")
            .choices
            .iter()
            .map(|c| c.title.as_str())
            .collect();
        assert_eq!(offered, vec!["Code.exe", "Slack.exe"]);
        assert_eq!(find(&items, "add").placeholder, "app.exe");
    }

    #[test]
    fn elsewhere_the_box_offers_running_apps_by_name_and_adds_their_identity() {
        let (mut ctx, _) = ctx_on("overrides-mac", Os::Mac, Session::whole());
        let mut pane = Overrides {
            apps: vec![("Safari".into(), "com.apple.Safari".into())],
            ..Overrides::default()
        };
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "add").choices[0].title, "Safari — com.apple.Safari");
        assert_eq!(find(&items, "add").placeholder, "com.example.app");
        pane.act(&mut ctx, "add.pick", 0, "");
        pane.act(&mut ctx, "add.go", 0, "");
        assert_eq!(stored(&ctx, "com.apple.safari")["strategy"], json!("clipboard"));
        let items = pane.build(&ctx);
        let added = find(&items, "apps")
            .rows
            .iter()
            .find(|row| row.id == "com.apple.safari")
            .unwrap();
        assert_eq!(added.cells[0], "Safari");
    }

    #[test]
    fn a_session_that_cannot_tell_apps_apart_says_the_rules_do_not_apply() {
        let session = Session {
            tier: Tier::Reduced,
            hotkey_available: true,
            paste_available: false,
            desktop_name: None,
            names_focused_app: false,
            tray_available: true,
        };
        let (ctx, _) = ctx_on("overrides-reduced", Os::Linux, session);
        let said = words(&Overrides::default().build(&ctx));
        assert!(said.contains(SESSION_NOTE));
        assert!(said.contains(cadent::facts::NO_PASTE_NOTE));
    }

    #[test]
    fn the_page_keeps_its_shape_whatever_is_selected() {
        let (mut ctx, _) = ctx("overrides-shape");
        let mut pane = Overrides::default();
        let base = pane.build(&ctx).len();
        pane.act(&mut ctx, "strategy", 0, "");
        assert_eq!(pane.build(&ctx).len(), base);
        pane.act(&mut ctx, "remove", 0, "");
        assert_eq!(pane.build(&ctx).len(), base);
        write(&mut ctx, &[]);
        assert_eq!(pane.build(&ctx).len(), base);
    }
}
