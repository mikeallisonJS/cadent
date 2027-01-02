//! WORKSPACE ▸ General: setup, run at login, the microphone and its meter,
//! the theme, and the overlay.

use crate::ctx::Ctx;
use crate::view::{self, row, Choice, Item, Page};
use cadent::link::{ToResident, Window};
use serde_json::{json, Value};

pub const NO_TRAY_NOTE: &str = "No system tray found, so Pause and Quit live here. On GNOME, the AppIndicator and KStatusNotifierItem Support extension adds one.";
pub const MIC_HINT: &str = "Capture retargets to the new device on the next dictation";

fn microphones(ctx: &Ctx) -> Vec<Choice> {
    let mut choices = vec![Choice::plain("", "System default")];
    choices.extend(ctx.devices.iter().map(|name| Choice::plain(name, name)));
    if let Some(configured) = &ctx.config.input_device {
        if !ctx.devices.contains(configured) {
            choices.push(Choice::plain(
                configured,
                &format!("{configured} (not connected)"),
            ));
        }
    }
    choices
}

fn themes() -> Vec<Choice> {
    vec![
        Choice::plain("system", "Follow system"),
        Choice::plain("light", "Light"),
        Choice::plain("dark", "Dark"),
    ]
}

pub fn build(ctx: &Ctx) -> Vec<Item> {
    let facts = &ctx.facts;
    let mut page = Page::new();
    page.add(view::title("General"));
    page.add(view::caps("Setup"));
    page.card(vec![(
        true,
        row("wizard", "Setup")
            .desc("Walk through microphone, model and hotkey again")
            .button("Run setup wizard"),
    )]);
    page.gap(view::GAP);
    page.add(view::caps("Basics"));
    page.card(vec![
        (
            true,
            row("autostart", facts.autostart_label)
                .desc("Run Cadent when you sign in")
                .check(ctx.config.autostart),
        ),
        (
            true,
            row("input_device", "Microphone")
                .desc("Which input device dictation records from")
                .hint(MIC_HINT)
                .combo(microphones(ctx), ctx.config.input_device.as_deref().unwrap_or("")),
        ),
        (
            true,
            row("meter", "Say something to check it")
                .desc("The bars follow your voice")
                .meter(),
        ),
        (
            true,
            row("theme", "Theme")
                .desc(facts.theme_subtitle)
                .combo(themes(), &ctx.config.theme),
        ),
        (
            !ctx.session.tray_available,
            row("tray", "System tray").desc(NO_TRAY_NOTE),
        ),
    ]);
    page.maybe(ctx.high_contrast, view::text(facts.high_contrast_reason, "hint"));
    let summary = facts.support_tier_summary.clone().unwrap_or_default();
    page.gap(if summary.is_empty() { 0 } else { view::GAP });
    page.maybe(!summary.is_empty(), view::caps("Session"));
    page.card(vec![(
        !summary.is_empty(),
        row("support", "Support").desc(&summary),
    )]);
    page.gap(if facts.has_overlay { view::GAP } else { 0 });
    page.maybe(facts.has_overlay, view::caps("Overlay"));
    page.card(vec![
        (
            facts.has_overlay,
            row("show_overlay", "Show overlay while dictating")
                .desc("Failures still appear, so a failed dictation is never silent")
                .check(ctx.config.show_overlay),
        ),
        (
            facts.has_overlay,
            row("overlay_snap", "Snap to guides")
                .desc("Soft-snap to the centre and the bottom margin when moving it")
                .check(ctx.config.overlay_snap),
        ),
        (
            facts.has_overlay,
            row("overlay_move", "Overlay position")
                .desc("Drag a stand-in pill; the real one stays click-through")
                .button("Move overlay…"),
        ),
    ]);
    page.items
}

/// True when the id was this pane's.
pub fn act(ctx: &mut Ctx, id: &str, number: i32, _text: &str) -> bool {
    match id {
        "wizard" => ctx.shell.tell(ToResident::Open {
            window: Window::Wizard,
            pane: String::new(),
        }),
        "autostart" | "show_overlay" | "overlay_snap" => ctx.set(&[(id, json!(number != 0))]),
        "input_device" => {
            let choices = microphones(ctx);
            let Some(choice) = choices.get(number as usize) else {
                return true;
            };
            let device = if choice.value.is_empty() {
                Value::Null
            } else {
                json!(choice.value)
            };
            ctx.set(&[("input_device", device)]);
        }
        "theme" => {
            if let Some(choice) = themes().get(number as usize) {
                ctx.set(&[("theme", json!(choice.value))]);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::testing::{ctx, ctx_on, raw_config};
    use crate::view::testing::{find, has, words};
    use cadent::facts::{Os, Session};
    use cadent::platform::Tier;

    #[test]
    fn the_page_reads_as_todays_does() {
        let (ctx, _) = ctx("general-copy");
        let items = build(&ctx);
        let said = words(&items);
        for expected in [
            "General",
            "SETUP",
            "Run setup wizard",
            "Walk through microphone, model and hotkey again",
            "BASICS",
            "Start with Windows",
            "Run Cadent when you sign in",
            "Microphone",
            "Which input device dictation records from",
            MIC_HINT,
            "Say something to check it",
            "The bars follow your voice",
            "Theme",
            "Follows your Windows app colour mode",
            "OVERLAY",
            "Show overlay while dictating",
            "Failures still appear, so a failed dictation is never silent",
            "Snap to guides",
            "Soft-snap to the centre and the bottom margin when moving it",
            "Overlay position",
            "Move overlay…",
        ] {
            assert!(said.contains(expected), "missing {expected:?}");
        }
        assert!(!said.contains("SESSION"));
    }

    #[test]
    fn run_at_login_is_named_by_the_platform() {
        let (mac, _) = ctx_on("general-mac", Os::Mac, Session::whole());
        assert_eq!(find(&build(&mac), "autostart").title, "Start at login");
        assert_eq!(
            find(&build(&mac), "theme").desc,
            "Follows your Mac's Appearance setting"
        );
    }

    #[test]
    fn the_microphone_list_starts_with_the_default_and_keeps_one_that_is_unplugged() {
        let (mut ctx, _) = ctx("general-mic");
        let titles = |ctx: &Ctx| -> Vec<String> {
            find(&build(ctx), "input_device")
                .choices
                .iter()
                .map(|c| c.title.clone())
                .collect()
        };
        assert_eq!(titles(&ctx), vec!["System default", "Headset", "Webcam"]);
        assert_eq!(find(&build(&ctx), "input_device").number, 0);
        act(&mut ctx, "input_device", 2, "");
        assert_eq!(ctx.config.input_device.as_deref(), Some("Webcam"));
        assert_eq!(raw_config(&ctx)["input_device"], json!("Webcam"));
        ctx.devices = vec!["Headset".into()];
        assert_eq!(
            titles(&ctx),
            vec!["System default", "Headset", "Webcam (not connected)"]
        );
        assert_eq!(find(&build(&ctx), "input_device").number, 2);
        act(&mut ctx, "input_device", 0, "");
        assert_eq!(ctx.config.input_device, None);
        assert_eq!(raw_config(&ctx)["input_device"], Value::Null);
    }

    #[test]
    fn a_change_is_written_at_once_and_the_resident_process_is_told() {
        let (mut ctx, log) = ctx("general-apply");
        assert!(act(&mut ctx, "autostart", 1, ""));
        assert!(act(&mut ctx, "show_overlay", 0, ""));
        assert!(act(&mut ctx, "theme", 2, ""));
        let raw = raw_config(&ctx);
        assert_eq!(raw["autostart"], json!(true));
        assert_eq!(raw["show_overlay"], json!(false));
        assert_eq!(raw["theme"], json!("dark"));
        assert_eq!(
            log.borrow().told,
            vec![ToResident::Changed, ToResident::Changed, ToResident::Changed]
        );
        assert!(find(&build(&ctx), "autostart").checked);
        assert_eq!(find(&build(&ctx), "theme").chosen(), "dark");
    }

    #[test]
    fn the_wizard_is_asked_of_the_resident_process() {
        let (mut ctx, log) = ctx("general-wizard");
        act(&mut ctx, "wizard", 0, "");
        assert_eq!(
            log.borrow().told,
            vec![ToResident::Open {
                window: Window::Wizard,
                pane: String::new()
            }]
        );
    }

    #[test]
    fn the_contrast_reason_shows_only_under_a_contrast_theme_and_the_theme_stays_usable() {
        let (mut ctx, _) = ctx("general-contrast");
        let reason = ctx.facts.high_contrast_reason;
        assert!(!words(&build(&ctx)).contains(reason));
        let before = build(&ctx).len();
        ctx.high_contrast = true;
        let items = build(&ctx);
        assert!(words(&items).contains(reason));
        assert!(find(&items, "theme").enabled);
        assert_eq!(items.len(), before);
    }

    #[test]
    fn a_session_with_no_overlay_shows_its_tier_and_no_overlay_card() {
        let session = Session {
            tier: Tier::Portal,
            hotkey_available: true,
            paste_available: true,
            desktop_name: Some("KDE Plasma".into()),
            names_focused_app: true,
            tray_available: true,
        };
        let (ctx, _) = ctx_on("general-portal", Os::Linux, session);
        let items = build(&ctx);
        assert!(words(&items).contains("Wayland session on KDE Plasma — Portal support"));
        assert!(!has(&items, "show_overlay"));
        assert!(!has(&items, "overlay_move"));
        assert!(has(&items, "support"));
    }

    #[test]
    fn an_id_that_is_not_the_panes_is_left_alone() {
        let (mut ctx, log) = ctx("general-other");
        assert!(!act(&mut ctx, "hotkey", 0, ""));
        assert!(log.borrow().told.is_empty());
    }
}
