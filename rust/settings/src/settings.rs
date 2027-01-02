//! The settings window: six panes under a grouped sidebar, with instant
//! apply. There is no OK and no Cancel; closing the window is being done.

use crate::ctx::Ctx;
use crate::panes::general;
use crate::panes::hotkeys::Hotkeys;
use crate::panes::overrides::Overrides;
use crate::panes::recent::Recent;
use crate::panes::speech::Speech;
use crate::panes::vocab::Vocab;
use crate::view::{self, Action, Item};
use cadent::link::{ToResident, ToWindow};
use serde_json::json;

pub const UNREADABLE_CONFIG: &str = "config.json couldn't be read, so Cadent started with default settings. Changes you make now won't survive a restart.";
pub const MOVE_MESSAGE: &str = "Drag the pill to where you want it, then choose Done.";
const SPEECH_MODEL: &str = "speech model";
/// The use of the window that names a cleanup model's file. It comes from a
/// file dialog whose answer could not be waited for, which on Linux is
/// every one, and so it may arrive on any pane.
pub const CHOSEN_FILE: &str = "llm_model_file";

/// `(id, title, the group it starts)`.
pub const NAV: [(&str, &str, &str); 7] = [
    ("general", "General", "WORKSPACE"),
    ("hotkeys", "Hotkeys", ""),
    ("speech", "Speech & cleanup", "TEXT"),
    ("vocabulary", "Vocabulary & snippets", ""),
    ("overrides", "App overrides", ""),
    ("history", "History", "PRIVACY"),
    ("about", "About", "CADENT"),
];

/// How near the centre line or the bottom margin a dragged pill has to come
/// before it is pulled onto it, as a fraction of the screen.
const SNAP: f64 = 0.04;

/// Soft-snap to the centre and to the bottom margin, where snapping is on.
/// A pill dragged well away from both is left where it was put.
pub fn snapped(x: f64, y: f64, snap: bool) -> (f64, f64) {
    if !snap {
        return (x, y);
    }
    (
        if (x - 0.5).abs() < SNAP { 0.5 } else { x },
        if y > 1.0 - SNAP * 1.5 { 1.0 } else { y },
    )
}

/// The pane a field of `config.json` is shown on, which is where a notice
/// about it goes. A field no pane shows is General's.
pub fn pane_of(field: &str) -> &'static str {
    match field {
        "hotkey" | "hotkey_mode" | "cleanup_hotkey" | "min_hold_ms" => "hotkeys",
        "stt_engine" | "stt_model" | "stt_device" | "cleanup_mode" | "llm_model_path" | "llm_max_tokens"
        | "llm_runtime" | "cleanup_min_kept" => "speech",
        "vocab_fuzzy_threshold" | "vocab_fuzzy_threshold_short" => "vocabulary",
        "app_overrides" | "injection_method" => "overrides",
        "history_enabled" | "history_retention_days" => "history",
        _ => "general",
    }
}

#[derive(Default)]
pub struct Settings {
    pub pane: usize,
    pub hotkeys: Hotkeys,
    pub speech: Speech,
    pub vocab: Vocab,
    pub overrides: Overrides,
    pub recent: Recent,
    /// Where the pill has been dragged to, while the overlay is being moved.
    moving: Option<(f64, f64)>,
    /// A dictation is recording, so the microphone is its and not the
    /// meter's.
    dictating: bool,
}

impl Settings {
    pub fn new(ctx: &mut Ctx, pane: &str) -> Settings {
        let mut settings = Settings::default();
        if ctx.standing.downloading.as_deref() == Some(SPEECH_MODEL) {
            settings.speech.download.started();
        }
        settings.go(ctx, pane);
        settings
    }

    pub fn pane_id(&self) -> &'static str {
        NAV[self.pane].0
    }

    /// Whether the microphone should be listened to: only while the page
    /// with the meter on it is the one on screen.
    pub fn wants_meter(&self) -> bool {
        self.pane_id() == "general" && !self.dictating
    }

    /// Open a pane by name. A name nobody knows leaves the pane as it is.
    pub fn go(&mut self, ctx: &mut Ctx, pane: &str) {
        let (pane, detail) = pane.split_once(':').unwrap_or((pane, ""));
        if let Some(index) = NAV.iter().position(|(id, _, _)| *id == pane) {
            self.switch(ctx, index);
            if pane == "overrides" && !detail.is_empty() {
                self.overrides.select(detail);
            }
        }
    }

    fn switch(&mut self, ctx: &mut Ctx, index: usize) {
        if index >= NAV.len() {
            return;
        }
        self.hotkeys.cancel(ctx);
        self.pane = index;
        if self.pane_id() == "overrides" {
            ctx.shell.tell(ToResident::ListApps);
        }
    }

    /// Pause and Quit are in the window's footer only where there is no tray
    /// to hold them.
    /// What a screen reader should be told when it changes.
    pub fn alerts(&self) -> crate::announce::Alerts {
        let (override_undo, already) = self.overrides.alerts();
        vec![
            ("chord", self.hotkeys.problem.clone()),
            ("download", self.speech.download.alert()),
            ("terms", self.vocab.undo_offer()),
            ("rules", override_undo),
            ("already", already),
        ]
    }

    pub fn footer(&self, ctx: &Ctx) -> bool {
        !ctx.session.tray_available
    }

    /// Notices about the whole window, above whichever pane is showing.
    pub fn banners(&self, ctx: &Ctx) -> Vec<Item> {
        let mut banners = Vec::new();
        if !ctx.readable {
            banners.push(view::notice(
                UNREADABLE_CONFIG,
                "warning",
                vec![
                    Action::link("config.open", "Open the file"),
                    Action::link("config.fresh", "Back it up and start fresh"),
                ],
            ));
        }
        if let Some(permission) = &ctx.facts.permission {
            if !ctx.standing.permission_granted {
                banners.push(view::notice(
                    permission.banner,
                    "warning",
                    vec![Action::link("permission.ask", permission.action_label)],
                ));
            }
        }
        banners
    }

    /// What this pane has to say about `config.json` itself: a field of its
    /// own that was edited outside Cadent, or that holds a value Cadent
    /// could not use. A quiet line in the pane that owns the field, never a
    /// dialog and never a Reload button.
    pub fn file_notes(&self, ctx: &Ctx) -> String {
        let here = |field: &str| pane_of(field) == self.pane_id();
        let mut notes: Vec<String> = ctx
            .divergence()
            .into_iter()
            .filter(|(field, _)| here(field))
            .map(|(field, value)| {
                format!(
                    "config.json was edited outside Cadent. `{field}` there is `{value}` and will apply next time you start."
                )
            })
            .collect();
        notes.extend(ctx.issues.iter().filter(|issue| here(&issue.field)).map(|issue| {
            format!(
                "config.json sets `{}` to `{}`, which isn't valid. Using `{}`.",
                issue.field, issue.file_value, issue.used
            )
        }));
        notes.join(" ")
    }

    pub fn items(&self, ctx: &Ctx) -> Vec<Item> {
        let notes = self.file_notes(ctx);
        let mut items = if notes.is_empty() {
            vec![view::blank(), view::blank()]
        } else {
            vec![view::notice(&notes, "", Vec::new()), view::space(view::GAP)]
        };
        items.extend(self.pane_items(ctx));
        items
    }

    fn pane_items(&self, ctx: &Ctx) -> Vec<Item> {
        match self.pane_id() {
            "general" => general::build(ctx),
            "hotkeys" => self.hotkeys.build(ctx),
            "speech" => self.speech.build(ctx),
            "vocabulary" => self.vocab.build(ctx),
            "overrides" => self.overrides.build(ctx),
            "about" => crate::panes::about::build(
                std::fs::read_to_string(ctx.data_dir.join(cadent::bring_over::MARKER))
                    .ok()
                    .as_deref(),
            ),
            _ => self.recent.build(ctx),
        }
    }

    /// The one thing here that is a mode: moving the overlay.
    pub fn modal(&self, ctx: &Ctx) -> (String, Vec<Item>) {
        let Some((x, y)) = self.moving else {
            return (String::new(), Vec::new());
        };
        (
            "Move overlay".to_string(),
            vec![
                view::text(MOVE_MESSAGE, ""),
                view::space(view::GAP),
                view::map("map", x, y, ctx.config.overlay_snap, ctx.machine.work_area_aspect),
                view::space(view::GAP),
                view::buttons(vec![
                    Action::new("overlay.reset", "Reset"),
                    Action::stretch(),
                    Action::new("overlay.done", "Done").kind("accent"),
                ]),
            ],
        )
    }

    fn stop_moving(&mut self, ctx: &mut Ctx) {
        if self.moving.take().is_some() {
            ctx.shell.tell(ToResident::PreviewPill { on: false, at: None });
        }
    }

    fn start_fresh(ctx: &mut Ctx) {
        let path = ctx.config_path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut backup = path.with_file_name(format!("{name}.broken"));
        let mut n = 1;
        while backup.exists() {
            n += 1;
            backup = path.with_file_name(format!("{name}.broken.{n}"));
        }
        if std::fs::rename(&path, &backup).is_ok() {
            ctx.reload();
            ctx.shell.tell(ToResident::Changed);
        }
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) {
        match id {
            "nav" => self.switch(ctx, number.max(0) as usize),
            "paused" => ctx.set(&[("paused", json!(number != 0))]),
            "quit" => ctx.shell.tell(ToResident::Quit),
            "config.open" => ctx.shell.open_path(&ctx.config_path()),
            "licences.open" => ctx.shell.open_licences(),
            "arrival.open" => ctx
                .shell
                .open_path(&ctx.data_dir.join(cadent::bring_over::MARKER)),
            "config.fresh" => Settings::start_fresh(ctx),
            "permission.ask" => ctx.shell.tell(ToResident::AskPermission),
            "overlay_move" => {
                let at = if ctx.config.overlay_position_custom {
                    (ctx.config.overlay_anchor_x, ctx.config.overlay_anchor_y)
                } else {
                    (0.5, 1.0)
                };
                self.moving = Some(at);
                ctx.shell.tell(ToResident::PreviewPill {
                    on: true,
                    at: Some(at),
                });
            }
            "map" => {
                let mut parts = text.split(',').filter_map(|part| part.trim().parse::<f64>().ok());
                if let (Some(x), Some(y), true) = (parts.next(), parts.next(), self.moving.is_some()) {
                    let at = snapped(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), ctx.config.overlay_snap);
                    self.moving = Some(at);
                    ctx.shell.tell(ToResident::PreviewPill {
                        on: true,
                        at: Some(at),
                    });
                }
            }
            "overlay.reset" => {
                self.stop_moving(ctx);
                ctx.set(&[
                    ("overlay_position_custom", json!(false)),
                    ("overlay_anchor_x", json!(0.5)),
                    ("overlay_anchor_y", json!(1.0)),
                ]);
            }
            "overlay.done" => {
                if let Some((x, y)) = self.moving {
                    self.stop_moving(ctx);
                    let round = |value: f64| (value * 10_000.0).round() / 10_000.0;
                    ctx.set(&[
                        ("overlay_position_custom", json!(true)),
                        ("overlay_anchor_x", json!(round(x))),
                        ("overlay_anchor_y", json!(round(y))),
                    ]);
                }
            }
            "modal.close" => self.stop_moving(ctx),
            "escape" => {
                if self.moving.is_some() {
                    self.stop_moving(ctx);
                } else {
                    self.hotkeys.cancel(ctx);
                }
            }
            CHOSEN_FILE => {
                if !text.is_empty() {
                    ctx.set(&[("llm_model_path", json!(text))]);
                }
            }
            "undo" => match self.pane_id() {
                "vocabulary" => self.vocab.undo(ctx),
                "overrides" => self.overrides.undo(ctx),
                _ => {}
            },
            _ => {
                let _ = match self.pane_id() {
                    "general" => general::act(ctx, id, number, text),
                    "hotkeys" => self.hotkeys.act(ctx, id, number, text),
                    "speech" => self.speech.act(ctx, id, number, text),
                    "vocabulary" => self.vocab.act(ctx, id, number, text),
                    "overrides" => self.overrides.act(ctx, id, number, text),
                    "about" => true,
                    _ => self.recent.act(ctx, id, number, text),
                };
            }
        }
    }

    /// News from the resident process.
    pub fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        match message {
            ToWindow::Show { pane } => self.go(ctx, &pane),
            ToWindow::Recording { on } => self.dictating = on,
            ToWindow::Changed => ctx.reload(),
            ToWindow::Standing(standing) => {
                if standing.downloading.as_deref() == Some(SPEECH_MODEL) && !self.speech.download.downloading
                {
                    self.speech.download.started();
                }
                ctx.standing = standing;
            }
            ToWindow::Key { keysym, down } => {
                self.hotkeys.key(ctx, keysym, down);
            }
            ToWindow::Download { what, done, total } if what == SPEECH_MODEL => {
                if !self.speech.download.downloading {
                    self.speech.download.started();
                }
                self.speech.download.progress(done, total);
            }
            ToWindow::Downloaded {
                what,
                ok,
                cancelled,
                detail,
            } if what == SPEECH_MODEL => {
                if cancelled {
                    self.speech.download.cancelled();
                } else {
                    self.speech.download.finished(ok, &detail);
                }
            }
            ToWindow::Apps { apps } => self.overrides.apps = apps,
            _ => {}
        }
    }

    /// The window is closing: give back what it borrowed.
    pub fn closing(&mut self, ctx: &mut Ctx) {
        self.hotkeys.cancel(ctx);
        self.stop_moving(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::testing::{ctx, ctx_on, raw_config};
    use crate::download::CANCEL_DOWNLOAD;
    use crate::view::testing::{action, find, has, words};
    use cadent::facts::{Os, Session};
    use cadent::link::Standing;

    #[test]
    fn todays_six_panes_in_three_groups_and_about_after_them() {
        let titles: Vec<&str> = NAV.iter().map(|(_, title, _)| *title).collect();
        assert_eq!(
            titles,
            vec![
                "General",
                "Hotkeys",
                "Speech & cleanup",
                "Vocabulary & snippets",
                "App overrides",
                "History",
                "About"
            ]
        );
        let groups: Vec<&str> = NAV
            .iter()
            .map(|(_, _, group)| *group)
            .filter(|g| !g.is_empty())
            .collect();
        assert_eq!(groups, vec!["WORKSPACE", "TEXT", "PRIVACY", "CADENT"]);
    }

    #[test]
    fn every_pane_builds_and_opens_on_its_own_title() {
        let (mut ctx, _) = ctx("settings-panes");
        let mut settings = Settings::new(&mut ctx, "");
        assert_eq!(settings.pane_id(), "general");
        for (index, (_, title, _)) in NAV.iter().enumerate() {
            settings.act(&mut ctx, "nav", index as i32, "");
            let items = settings.items(&ctx);
            assert_eq!(
                items.iter().find(|item| item.kind == "title").unwrap().title,
                *title
            );
        }
    }

    #[test]
    fn a_window_can_be_opened_on_a_pane_and_sent_to_another() {
        let (mut ctx, _) = ctx("settings-go");
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        assert_eq!(settings.pane_id(), "hotkeys");
        settings.told(
            &mut ctx,
            ToWindow::Show {
                pane: "history".into(),
            },
        );
        assert_eq!(settings.pane_id(), "history");
        settings.told(&mut ctx, ToWindow::Show { pane: String::new() });
        assert_eq!(settings.pane_id(), "history", "a plain raise keeps the pane");
        settings.told(
            &mut ctx,
            ToWindow::Show {
                pane: "overrides:notepad.exe".into(),
            },
        );
        let items = settings.items(&ctx);
        let table = find(&items, "apps");
        assert_eq!(table.rows[table.step as usize].id, "notepad.exe");
    }

    #[test]
    fn only_the_general_pane_listens_to_the_microphone() {
        let (mut ctx, _) = ctx("settings-meter");
        let mut settings = Settings::new(&mut ctx, "general");
        assert!(settings.wants_meter());
        settings.act(&mut ctx, "nav", 2, "");
        assert!(!settings.wants_meter());
    }

    #[test]
    fn the_meter_lets_go_of_the_microphone_while_a_dictation_records() {
        let (mut ctx, _) = ctx("settings-meter-dictating");
        let mut settings = Settings::new(&mut ctx, "general");
        settings.told(&mut ctx, ToWindow::Recording { on: true });
        assert!(!settings.wants_meter());
        settings.told(&mut ctx, ToWindow::Recording { on: false });
        assert!(settings.wants_meter());
    }

    #[test]
    fn leaving_the_hotkeys_pane_gives_the_keys_back() {
        let (mut ctx, log) = ctx("settings-leave");
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        settings.act(&mut ctx, "hotkey", 0, "");
        assert!(settings.hotkeys.recording());
        settings.act(&mut ctx, "nav", 0, "");
        assert!(!settings.hotkeys.recording());
        assert_eq!(
            log.borrow().told,
            vec![
                ToResident::Capture { on: true },
                ToResident::Capture { on: false }
            ]
        );
    }

    #[test]
    fn keys_from_the_tap_reach_the_recorder() {
        let (mut ctx, _) = ctx("settings-keys");
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        settings.act(&mut ctx, "cleanup_hotkey", 0, "");
        for (keysym, down) in [(0xFFE3, true), (0xFFC6, true), (0xFFC6, false), (0xFFE3, false)] {
            settings.told(&mut ctx, ToWindow::Key { keysym, down });
        }
        assert_eq!(ctx.config.cleanup_hotkey, "<ctrl>+f9");
    }

    #[test]
    fn pause_and_quit_are_in_the_window_only_where_there_is_no_tray() {
        let (mut ctx, log) = ctx("settings-pause");
        let mut settings = Settings::new(&mut ctx, "");
        assert!(!settings.footer(&ctx));
        assert!(!has(&settings.items(&ctx), "tray"));
        ctx.session.tray_available = false;
        assert!(settings.footer(&ctx));
        assert_eq!(
            find(&settings.items(&ctx), "tray").desc,
            crate::panes::general::NO_TRAY_NOTE
        );
        settings.act(&mut ctx, "paused", 1, "");
        assert_eq!(raw_config(&ctx)["paused"], json!(true));
        settings.act(&mut ctx, "quit", 0, "");
        assert_eq!(log.borrow().told, vec![ToResident::Changed, ToResident::Quit]);
    }

    #[test]
    fn a_change_made_elsewhere_is_read_back() {
        let (mut ctx, _) = ctx("settings-changed");
        let mut settings = Settings::new(&mut ctx, "speech");
        assert!(!find(&settings.items(&ctx), "cleanup_mode").checked);
        let mut raw = raw_config(&ctx);
        raw["cleanup_mode"] = json!(true);
        std::fs::write(ctx.config_path(), raw.to_string()).unwrap();
        settings.told(&mut ctx, ToWindow::Changed);
        assert!(find(&settings.items(&ctx), "cleanup_mode").checked);
    }

    #[test]
    fn a_config_that_cannot_be_read_gets_a_banner_and_a_way_out() {
        let (mut ctx, log) = ctx("settings-broken");
        std::fs::write(ctx.config_path(), "{nope").unwrap();
        ctx.reload();
        let mut settings = Settings::new(&mut ctx, "");
        let banners = settings.banners(&ctx);
        assert_eq!(banners.len(), 1);
        assert_eq!(banners[0].title, UNREADABLE_CONFIG);
        assert_eq!(action(&banners, "config.open").label, "Open the file");
        assert_eq!(
            action(&banners, "config.fresh").label,
            "Back it up and start fresh"
        );
        settings.act(&mut ctx, "theme", 1, "");
        assert_eq!(std::fs::read_to_string(ctx.config_path()).unwrap(), "{nope");
        settings.act(&mut ctx, "config.fresh", 0, "");
        assert!(ctx.readable);
        assert!(settings.banners(&ctx).is_empty());
        let backup = ctx.config_path().with_file_name("config.json.broken");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "{nope");
        assert_eq!(raw_config(&ctx)["theme"], json!("system"));
        assert!(log.borrow().told.contains(&ToResident::Changed));
        std::fs::write(ctx.config_path(), "[]").unwrap();
        settings.act(&mut ctx, "config.fresh", 0, "");
        assert!(ctx.config_path().with_file_name("config.json.broken.2").exists());
    }

    #[test]
    fn the_permission_banner_uses_the_platforms_words_and_goes_when_granted() {
        let (mut ctx, log) = ctx_on("settings-permission", Os::Mac, Session::whole());
        let mut settings = Settings::new(&mut ctx, "");
        assert!(settings.banners(&ctx).is_empty());
        settings.told(
            &mut ctx,
            ToWindow::Standing(Standing {
                permission_granted: false,
                ..Standing::default()
            }),
        );
        let banners = settings.banners(&ctx);
        assert!(banners[0].title.contains("Accessibility permission"));
        assert_eq!(action(&banners, "permission.ask").label, "Open System Settings");
        settings.act(&mut ctx, "permission.ask", 0, "");
        assert_eq!(log.borrow().told, vec![ToResident::AskPermission]);
        let (mut windows, _) = ctx_on("settings-nopermission", Os::Windows, Session::whole());
        windows.standing.permission_granted = false;
        assert!(Settings::new(&mut windows, "").banners(&windows).is_empty());
    }

    #[test]
    fn moving_the_overlay_shows_the_real_pill_and_writes_only_on_done() {
        let (mut ctx, log) = ctx("settings-move");
        let mut settings = Settings::new(&mut ctx, "");
        assert!(settings.modal(&ctx).1.is_empty());
        settings.act(&mut ctx, "overlay_move", 0, "");
        let (title, items) = settings.modal(&ctx);
        assert_eq!(title, "Move overlay");
        assert!(words(&items).contains(MOVE_MESSAGE));
        let map = find(&items, "map");
        assert_eq!((map.x, map.y, map.checked), (0.5, 1.0, true));
        settings.act(&mut ctx, "map", 0, "0.25,0.4");
        assert_eq!(
            log.borrow().told,
            vec![
                ToResident::PreviewPill {
                    on: true,
                    at: Some((0.5, 1.0))
                },
                ToResident::PreviewPill {
                    on: true,
                    at: Some((0.25, 0.4))
                },
            ],
            "the drag writes nothing"
        );
        settings.act(&mut ctx, "overlay.done", 0, "");
        let raw = raw_config(&ctx);
        assert_eq!(raw["overlay_position_custom"], json!(true));
        assert_eq!(raw["overlay_anchor_x"], json!(0.25));
        assert_eq!(raw["overlay_anchor_y"], json!(0.4));
        assert!(settings.modal(&ctx).1.is_empty());
        assert_eq!(
            log.borrow().told[2..],
            [
                ToResident::PreviewPill { on: false, at: None },
                ToResident::Changed
            ]
        );
    }

    #[test]
    fn reset_puts_the_overlay_back_and_escape_leaves_it_where_it_was() {
        let (mut ctx, _) = ctx("settings-reset");
        let mut settings = Settings::new(&mut ctx, "");
        settings.act(&mut ctx, "overlay_move", 0, "");
        settings.act(&mut ctx, "map", 0, "0.1,0.1");
        settings.act(&mut ctx, "overlay.done", 0, "");
        settings.act(&mut ctx, "overlay_move", 0, "");
        assert_eq!(find(&settings.modal(&ctx).1, "map").x, 0.1);
        settings.act(&mut ctx, "map", 0, "0.9,0.9");
        settings.act(&mut ctx, "escape", 0, "");
        assert!(settings.modal(&ctx).1.is_empty());
        assert_eq!(raw_config(&ctx)["overlay_anchor_x"], json!(0.1));
        settings.act(&mut ctx, "overlay_move", 0, "");
        settings.act(&mut ctx, "overlay.reset", 0, "");
        let raw = raw_config(&ctx);
        assert_eq!(raw["overlay_position_custom"], json!(false));
        assert_eq!(
            (raw["overlay_anchor_x"].clone(), raw["overlay_anchor_y"].clone()),
            (json!(0.5), json!(1.0))
        );
    }

    #[test]
    fn snapping_pulls_to_the_guides_and_a_far_drag_is_left_alone() {
        assert_eq!(snapped(0.52, 0.5, true), (0.5, 0.5));
        assert_eq!(snapped(0.3, 0.97, true), (0.3, 1.0));
        assert_eq!(snapped(0.3, 0.6, true), (0.3, 0.6));
        assert_eq!(snapped(0.52, 0.97, false), (0.52, 0.97));
        let (mut ctx, log) = ctx("settings-snap");
        let mut settings = Settings::new(&mut ctx, "");
        settings.act(&mut ctx, "overlay_move", 0, "");
        settings.act(&mut ctx, "map", 0, "0.51,0.98");
        assert_eq!(
            log.borrow().told.last(),
            Some(&ToResident::PreviewPill {
                on: true,
                at: Some((0.5, 1.0))
            })
        );
        ctx.set(&[("overlay_snap", json!(false))]);
        settings.act(&mut ctx, "map", 0, "0.51,0.98");
        assert_eq!(find(&settings.modal(&ctx).1, "map").x, 0.51);
    }

    #[test]
    fn an_edit_made_outside_cadent_is_shown_quietly_in_the_pane_that_owns_the_field() {
        let (mut ctx, log) = ctx("settings-divergence");
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        assert_eq!(settings.file_notes(&ctx), "");
        let shape = settings.items(&ctx).len();
        let mut raw = raw_config(&ctx);
        raw["hotkey_mode"] = json!("hold");
        raw["theme"] = json!("dark");
        std::fs::write(ctx.config_path(), raw.to_string()).unwrap();
        ctx.peek();
        assert_eq!(
            settings.file_notes(&ctx),
            "config.json was edited outside Cadent. `hotkey_mode` there is `hold` and will apply next time you start."
        );
        let items = settings.items(&ctx);
        assert_eq!(items[0].kind, "notice");
        assert!(items[0].actions.is_empty(), "no Reload button");
        assert_eq!(items.len(), shape);
        assert_eq!(
            find(&items, "hotkey_mode").chosen(),
            "tap_or_hold",
            "Cadent is still running on what it read"
        );
        settings.act(&mut ctx, "nav", 0, "");
        assert!(settings.file_notes(&ctx).contains("`theme` there is `dark`"));
        assert!(log.borrow().told.is_empty(), "looking tells nobody anything");
        settings.told(&mut ctx, ToWindow::Changed);
        assert_eq!(
            settings.file_notes(&ctx),
            "",
            "once Cadent has read the file there is nothing to say"
        );
        assert_eq!(find(&settings.items(&ctx), "theme").chosen(), "dark");
    }

    #[test]
    fn a_value_the_file_holds_that_is_not_valid_is_reported_in_its_own_pane() {
        let (mut ctx, _) = ctx("settings-sanitize");
        let mut raw = raw_config(&ctx);
        raw["hotkey_mode"] = json!("sometimes");
        raw["history_retention_days"] = json!("a while");
        std::fs::write(ctx.config_path(), raw.to_string()).unwrap();
        ctx.reload();
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        assert_eq!(
            settings.file_notes(&ctx),
            "config.json sets `hotkey_mode` to `sometimes`, which isn't valid. Using `tap_or_hold`."
        );
        settings.act(&mut ctx, "nav", 5, "");
        assert_eq!(
            settings.file_notes(&ctx),
            "config.json sets `history_retention_days` to `a while`, which isn't valid. Using `0`."
        );
        settings.act(&mut ctx, "nav", 0, "");
        assert_eq!(settings.file_notes(&ctx), "");
        settings.act(&mut ctx, "nav", 1, "");
        settings.act(&mut ctx, "hotkey_mode", 0, "");
        assert_eq!(
            settings.file_notes(&ctx),
            "",
            "choosing a value puts a valid one in the file"
        );
    }

    #[test]
    fn a_file_chosen_late_is_taken_on_whatever_pane_is_showing() {
        let (mut ctx, log) = ctx("settings-late-file");
        let mut settings = Settings::new(&mut ctx, "speech");
        let before = ctx.config.llm_model_path.clone();
        settings.act(&mut ctx, "nav", 0, "");
        settings.act(&mut ctx, CHOSEN_FILE, 0, "");
        assert_eq!(ctx.config.llm_model_path, before);
        assert!(log.borrow().told.is_empty());
        settings.act(&mut ctx, CHOSEN_FILE, 0, "/home/me/models/mine.gguf");
        assert_eq!(ctx.config.llm_model_path, "/home/me/models/mine.gguf");
        assert_eq!(
            raw_config(&ctx)["llm_model_path"],
            json!("/home/me/models/mine.gguf")
        );
        assert_eq!(log.borrow().told.len(), 1);
    }

    #[test]
    fn every_field_has_a_pane_for_its_notice() {
        for (field, pane) in [
            ("hotkey", "hotkeys"),
            ("stt_model", "speech"),
            ("app_overrides", "overrides"),
            ("history_retention_days", "history"),
            ("theme", "general"),
            ("something_new", "general"),
        ] {
            assert_eq!(pane_of(field), pane);
            assert!(NAV.iter().any(|(id, _, _)| *id == pane));
        }
    }

    #[test]
    fn a_download_already_running_is_found_running() {
        let (mut ctx, _) = ctx("settings-adopt");
        ctx.standing.downloading = Some("speech model".into());
        let mut settings = Settings::new(&mut ctx, "speech");
        assert_eq!(action(&settings.items(&ctx), "download").label, CANCEL_DOWNLOAD);
        settings.told(
            &mut ctx,
            ToWindow::Download {
                what: "speech model".into(),
                done: 100_000_000,
                total: 400_000_000,
            },
        );
        assert!(words(&settings.items(&ctx)).contains("100 MB of 400 MB"));
        settings.told(
            &mut ctx,
            ToWindow::Download {
                what: "cleanup model".into(),
                done: 1,
                total: 2,
            },
        );
        assert!(words(&settings.items(&ctx)).contains("100 MB of 400 MB"));
        settings.told(
            &mut ctx,
            ToWindow::Downloaded {
                what: "speech model".into(),
                ok: false,
                cancelled: true,
                detail: String::new(),
            },
        );
        assert!(words(&settings.items(&ctx)).contains("Download cancelled."));
    }

    #[test]
    fn opening_app_overrides_asks_what_is_running() {
        let (mut ctx, log) = ctx("settings-apps");
        let mut settings = Settings::new(&mut ctx, "overrides");
        assert_eq!(log.borrow().told, vec![ToResident::ListApps]);
        settings.told(
            &mut ctx,
            ToWindow::Apps {
                apps: vec![("slack.exe".into(), "slack.exe".into())],
            },
        );
        assert_eq!(find(&settings.items(&ctx), "add").choices.len(), 1);
        assert!(has(&settings.items(&ctx), "apps"));
    }

    #[test]
    fn undo_goes_to_the_pane_that_is_showing() {
        let (mut ctx, _) = ctx("settings-undo");
        let mut settings = Settings::new(&mut ctx, "overrides");
        settings.act(&mut ctx, "apps", 0, "");
        settings.act(&mut ctx, "remove", 0, "");
        assert_eq!(ctx.config.app_overrides.len(), 8);
        settings.act(&mut ctx, "undo", 0, "");
        assert_eq!(ctx.config.app_overrides.len(), 9);
    }

    #[test]
    fn an_undo_on_offer_and_an_app_that_has_a_rule_are_said_aloud() {
        use crate::announce::Announcer;
        let (mut ctx, _) = ctx("settings-alerts");
        let mut settings = Settings::new(&mut ctx, "overrides");
        let mut announcer = Announcer::default();
        assert_eq!(announcer.hear(settings.alerts(), None), None);
        settings.act(&mut ctx, "apps", 0, "");
        assert_eq!(announcer.hear(settings.alerts(), None), None);
        settings.act(&mut ctx, "remove", 0, "");
        let said = announcer.hear(settings.alerts(), None).unwrap();
        assert!(said.starts_with("Removed "), "{said}");
        settings.act(&mut ctx, "undo", 0, "");
        assert_eq!(announcer.hear(settings.alerts(), None), None);
        settings.act(&mut ctx, "add", 1, "NOTEPAD.EXE");
        assert_eq!(
            announcer.hear(settings.alerts(), None).as_deref(),
            Some("notepad.exe already has an override.")
        );
    }

    #[test]
    fn closing_gives_back_the_keys_and_the_pill() {
        let (mut ctx, log) = ctx("settings-close");
        let mut settings = Settings::new(&mut ctx, "hotkeys");
        settings.act(&mut ctx, "hotkey", 0, "");
        settings.act(&mut ctx, "overlay_move", 0, "");
        settings.closing(&mut ctx);
        let told = log.borrow().told.clone();
        assert!(told.contains(&ToResident::Capture { on: false }));
        assert!(told.contains(&ToResident::PreviewPill { on: false, at: None }));
    }
}
