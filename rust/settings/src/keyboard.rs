//! The keyboard, through the real markup: every control is reached with Tab
//! in the order it is read, and answers the keys its kind answers. Run with
//! no screen, on the toolkit's own testing backend, so it runs wherever the
//! tests do.

use crate::bridge::Items;
use crate::ctx::testing::ctx;
use crate::ctx::Ctx;
use crate::history_view::HistoryView;
use crate::panes::general;
use crate::panes::hotkeys::Hotkeys;
use crate::panes::overrides::Overrides;
use crate::panes::recent::Recent;
use crate::panes::speech::Speech;
use crate::panes::vocab::Vocab;
use crate::settings::{Settings, NAV};
use crate::view;
use crate::wizard::Wizard;
use crate::{HistoryWindow, Nav, SettingsWindow, WizardWindow};
use i_slint_backend_testing as testing;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

type Acts = Rc<RefCell<Vec<(String, i32, String)>>>;

/// The toolkit's testing backend, which draws nothing and needs no screen.
/// It is set once for the process, so every check here runs from the one
/// test at the bottom of this file, on one thread.
fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(testing::init_no_event_loop);
}

fn key(key: Key) -> SharedString {
    SharedString::from(key)
}

/// Press and let go of each key in turn, as the window system reports them.
fn press<W: ComponentHandle>(ui: &W, text: &str) {
    for character in text.chars() {
        let text = SharedString::from(character.to_string());
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    }
}

fn tab<W: ComponentHandle>(ui: &W, times: usize) {
    for _ in 0..times {
        press(ui, &key(Key::Tab));
    }
}

fn press_with_control<W: ComponentHandle>(ui: &W, text: &str) {
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: key(Key::Control),
    });
    press(ui, text);
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: key(Key::Control),
    });
}

fn activate<W: ComponentHandle>(ui: &W) {
    ui.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
}

fn settings_window(items: Vec<view::Item>, modal: Vec<view::Item>) -> (SettingsWindow, Acts, Items, Items) {
    start();
    let ui = SettingsWindow::new().unwrap();
    let (page, card) = (Items::default(), Items::default());
    page.set(items);
    card.set(modal);
    ui.set_items(page.model());
    ui.set_modal(card.model());
    ui.set_nav(ModelRc::new(VecModel::from(
        NAV.iter()
            .map(|(id, title, group)| Nav {
                id: (*id).into(),
                title: (*title).into(),
                group: (*group).into(),
            })
            .collect::<Vec<_>>(),
    )));
    let acts: Acts = Rc::default();
    let log = acts.clone();
    ui.on_act(move |id, number, text| log.borrow_mut().push((id.to_string(), number, text.to_string())));
    ui.show().unwrap();
    activate(&ui);
    (ui, acts, page, card)
}

/// What the control reached after `tabs` presses of Tab is, found by asking
/// it to do what its kind does: Space, then Down, then Enter, then a letter,
/// then leaving it, which is when a box of several lines is committed.
fn reached(build: &dyn Fn() -> (SettingsWindow, Acts, Items, Items), tabs: usize) -> Option<String> {
    let (ui, acts, _page, _modal) = build();
    tab(&ui, tabs);
    acts.borrow_mut().clear();
    for probe in [
        SharedString::from(" "),
        key(Key::DownArrow),
        key(Key::Return),
        SharedString::from("q"),
        key(Key::Return),
        key(Key::Tab),
    ] {
        press(&ui, &probe);
        if let Some((id, _, _)) = acts.borrow().iter().find(|(id, _, _)| !id.ends_with(".blur")) {
            return Some(id.clone());
        }
    }
    None
}

/// The ids of the controls Tab reaches, in order, until it comes round.
fn tab_order(items: &dyn Fn() -> Vec<view::Item>) -> Vec<String> {
    let build = || settings_window(items(), Vec::new());
    let mut order: Vec<String> = Vec::new();
    for tabs in 1..40 {
        let Some(id) = reached(&build, tabs) else {
            continue;
        };
        if order.first() == Some(&id) {
            break;
        }
        order.push(id);
    }
    order
}

fn with_ctx(name: &str) -> Ctx {
    let (ctx, _) = ctx(name);
    std::fs::write(
        ctx.vocab_path(),
        r#"{"terms": ["Kubernetes", {"term": "Cadent", "soundsLike": ["kay dent"]}]}"#,
    )
    .unwrap();
    std::fs::write(ctx.snippets_path(), r#"{"my address": "1 Main Street"}"#).unwrap();
    ctx
}

fn tab_reaches_every_control_on_the_general_page_in_reading_order() {
    let ctx = with_ctx("keys-general");
    assert_eq!(
        tab_order(&|| general::build(&ctx)),
        vec![
            "nav",
            "wizard",
            "autostart",
            "input_device",
            "theme",
            "show_overlay",
            "overlay_snap",
            "overlay_move"
        ]
    );
}

fn tab_reaches_every_control_on_the_hotkeys_page() {
    let ctx = with_ctx("keys-hotkeys");
    assert_eq!(
        tab_order(&|| Hotkeys::default().build(&ctx)),
        vec![
            "nav",
            "hotkey",
            "hotkey_mode",
            "cleanup_hotkey",
            "sided",
            "min_hold_ms"
        ]
    );
}

fn tab_reaches_every_control_on_the_speech_page_with_advanced_open() {
    let ctx = with_ctx("keys-speech");
    let pane = Speech {
        advanced: true,
        ..Speech::default()
    };
    assert_eq!(
        tab_order(&|| pane.build(&ctx)),
        vec![
            "nav",
            "stt_model",
            "download",
            "cleanup_mode",
            "llm_model_path",
            "cleanup_min_kept",
            "advanced",
            "stt_device",
            "llm_runtime"
        ]
    );
}

fn tab_reaches_every_control_on_the_vocabulary_page() {
    let mut ctx = with_ctx("keys-vocab");
    let mut pane = Vocab::default();
    pane.act(&mut ctx, "terms", 0, "");
    assert_eq!(
        tab_order(&|| pane.build(&ctx)),
        vec![
            "nav",
            "vocab.filter",
            "terms",
            "term",
            "aliases",
            "vocab.add",
            "vocab.up",
            "vocab.down",
            "vocab.remove",
            "vocab.open",
            "triggers",
            "trigger",
            "replacement",
            "snippet.add",
            "snippet.remove",
            "snippets.open"
        ]
    );
}

fn tab_reaches_every_control_on_the_overrides_page() {
    let ctx = with_ctx("keys-overrides");
    assert_eq!(
        tab_order(&|| Overrides::default().build(&ctx)),
        vec![
            "nav",
            "apps",
            "strategy",
            "paste_chord",
            "settle_delay_ms",
            "restore_clipboard",
            "add",
            "add.go",
            "remove",
            "restore",
            "config.open"
        ]
    );
}

fn tab_reaches_every_control_on_the_history_page() {
    let ctx = with_ctx("keys-recent");
    let history = cadent::history::History::open(&ctx.history_path()).unwrap();
    history.add("one", 1.0, "a.exe", "raw").unwrap();
    assert_eq!(
        tab_order(&|| Recent::default().build(&ctx)),
        vec!["nav", "history_retention_days", "recent"]
    );
}

fn each_kind_of_control_answers_its_keys() {
    let ctx = with_ctx("keys-kinds");
    let hotkeys = Hotkeys::default();
    let build = || settings_window(hotkeys.build(&ctx), Vec::new());

    let (ui, acts, _p, _m) = build();
    tab(&ui, 1);
    press(&ui, &key(Key::DownArrow));
    press(&ui, &key(Key::DownArrow));
    press(&ui, &key(Key::UpArrow));
    let asked: Vec<i32> = acts.borrow().iter().map(|(_, number, _)| *number).collect();
    assert!(acts.borrow().iter().all(|(id, _, _)| id == "nav"));
    assert_eq!(
        asked,
        vec![1, 1],
        "Down in the sidebar asks for the next pane, and Up at the top for none"
    );

    let (ui, acts, _p, _m) = build();
    tab(&ui, 3);
    press(&ui, &key(Key::UpArrow));
    assert_eq!(
        acts.borrow().last(),
        Some(&("hotkey_mode".to_string(), 1, String::new()))
    );
    press(&ui, " ");
    press(&ui, &key(Key::Home));
    press(&ui, &key(Key::Return));
    assert_eq!(
        acts.borrow().last(),
        Some(&("hotkey_mode".to_string(), 0, String::new())),
        "Space opens a drop-down, Home goes to its first row and Enter takes it"
    );
    acts.borrow_mut().clear();
    press(&ui, " ");
    press(&ui, &key(Key::Escape));
    assert!(
        acts.borrow().is_empty(),
        "Escape closes a drop-down and changes nothing"
    );

    let (ui, acts, _p, _m) = build();
    tab(&ui, 5);
    press(&ui, " ");
    assert_eq!(
        acts.borrow().last(),
        Some(&("sided".to_string(), 1, String::new()))
    );

    let (ui, acts, _p, _m) = build();
    tab(&ui, 6);
    press(&ui, &key(Key::UpArrow));
    assert_eq!(
        acts.borrow().last(),
        Some(&("min_hold_ms".to_string(), 250, String::new()))
    );
    press(&ui, &key(Key::DownArrow));
    assert_eq!(
        acts.borrow().last(),
        Some(&("min_hold_ms".to_string(), 150, String::new()))
    );
    press(&ui, &key(Key::End));
    assert_eq!(
        acts.borrow().last(),
        Some(&("min_hold_ms".to_string(), 2000, String::new()))
    );
    press(&ui, "7");
    press(&ui, "5");
    assert_eq!(
        acts.borrow().last(),
        Some(&("min_hold_ms".to_string(), 75, String::new())),
        "digits typed into a spin box are its value"
    );
}

fn a_chord_being_recorded_swallows_the_keys_and_escape_cancels() {
    let mut ctx = with_ctx("keys-chord");
    let mut hotkeys = Hotkeys::default();
    hotkeys.act(&mut ctx, "hotkey", 0, "");
    let (ui, acts, _p, _m) = settings_window(hotkeys.build(&ctx), Vec::new());
    tab(&ui, 2);
    press(&ui, " ");
    press(&ui, &key(Key::Return));
    press(&ui, "a");
    assert!(
        acts.borrow().is_empty(),
        "no key presses the button while it is listening: {:?}",
        acts.borrow()
    );
    press(&ui, &key(Key::Escape));
    assert_eq!(
        *acts.borrow(),
        vec![("hotkey.escape".to_string(), 0, String::new())]
    );
}

fn a_table_is_walked_with_the_arrows_and_delete_removes() {
    let ctx = with_ctx("keys-table");
    let (ui, acts, _p, _m) = settings_window(Overrides::default().build(&ctx), Vec::new());
    tab(&ui, 2);
    press(&ui, &key(Key::DownArrow));
    press(&ui, &key(Key::End));
    press(&ui, &key(Key::Home));
    press(&ui, &key(Key::Delete));
    let seen: Vec<(String, i32)> = acts.borrow().iter().map(|(id, n, _)| (id.clone(), *n)).collect();
    assert_eq!(
        seen,
        vec![
            ("apps".to_string(), 1),
            ("apps".to_string(), 8),
            ("apps".to_string(), 0),
            ("apps.remove".to_string(), 0)
        ]
    );
}

fn a_text_box_commits_on_enter_and_the_filter_as_it_is_typed() {
    let mut ctx = with_ctx("keys-text");
    let mut pane = Vocab::default();
    pane.act(&mut ctx, "terms", 0, "");
    let (ui, acts, _p, _m) = settings_window(pane.build(&ctx), Vec::new());
    tab(&ui, 2);
    press(&ui, "ku");
    assert_eq!(
        *acts.borrow(),
        vec![
            ("vocab.filter".to_string(), 0, "k".to_string()),
            ("vocab.filter".to_string(), 0, "ku".to_string())
        ]
    );
    tab(&ui, 2);
    assert_eq!(
        acts.borrow().last(),
        Some(&("vocab.filter".to_string(), 1, "ku".to_string())),
        "leaving a box commits what was typed in it"
    );
    acts.borrow_mut().clear();
    press(&ui, "X");
    assert!(
        acts.borrow().is_empty(),
        "a term is not written while it is typed"
    );
    press(&ui, &key(Key::Return));
    let committed = acts.borrow().last().cloned().unwrap();
    assert_eq!(committed.0, "term");
    assert!(
        committed.2 == "X" || committed.2 == "XKubernetes",
        "Enter commits what is in the box: the letter alone where tabbing in selects the text, as on Windows, and before the text where it does not, as on a Mac: {:?}",
        committed.2
    );
}

fn ctrl_z_undoes_from_anywhere_on_the_page_and_escape_closes_a_modal() {
    let mut ctx = with_ctx("keys-undo");
    let (ui, acts, _p, _m) = settings_window(Overrides::default().build(&ctx), Vec::new());
    tab(&ui, 3);
    press_with_control(&ui, "z");
    assert_eq!(
        acts.borrow().last(),
        Some(&("undo".to_string(), 0, String::new()))
    );

    let mut settings = Settings::new(&mut ctx, "general");
    settings.act(&mut ctx, "overlay_move", 0, "");
    let (ui, acts, _p, _m) = settings_window(settings.items(&ctx), settings.modal(&ctx).1);
    tab(&ui, 1);
    press(&ui, &key(Key::RightArrow));
    let moved = acts.borrow().last().cloned().unwrap();
    assert_eq!(
        moved.0, "map",
        "the overlay is moved with the arrow keys: {moved:?}"
    );
    tab(&ui, 1);
    press(&ui, " ");
    assert_eq!(
        acts.borrow().last().map(|(id, _, _)| id.as_str()),
        Some("overlay.reset")
    );
    press(&ui, &key(Key::Escape));
    assert_eq!(
        acts.borrow().last().map(|(id, _, _)| id.as_str()),
        Some("modal.close")
    );
}

fn wizard_window(wizard: &Wizard, ctx: &Ctx) -> (WizardWindow, Acts, Items) {
    start();
    let ui = WizardWindow::new().unwrap();
    let items = Items::default();
    items.set(wizard.items(ctx));
    ui.set_items(items.model());
    let frame = wizard.frame();
    ui.set_can_back(frame.can_back);
    ui.set_can_skip(frame.can_skip);
    ui.set_can_next(frame.can_next);
    let acts: Acts = Rc::default();
    let log = acts.clone();
    ui.on_act(move |id, number, text| log.borrow_mut().push((id.to_string(), number, text.to_string())));
    ui.show().unwrap();
    activate(&ui);
    (ui, acts, items)
}

fn the_wizard_is_walked_with_tab_and_escape_asks_to_leave() {
    let ctx = with_ctx("keys-wizard");
    let mut wizard = Wizard::new(&ctx);
    wizard.jump(2);
    let mut order = Vec::new();
    for tabs in 1..8 {
        let (ui, acts, _items) = wizard_window(&wizard, &ctx);
        tab(&ui, tabs);
        press(&ui, " ");
        if acts.borrow().is_empty() {
            press(&ui, &key(Key::Home));
            press(&ui, &key(Key::Return));
        }
        let first = acts.borrow().first().map(|(id, _, _)| id.clone());
        if let Some(id) = first {
            if order.first() == Some(&id) {
                break;
            }
            order.push(id);
        }
    }
    assert_eq!(order, vec!["model", "download", "back", "skip"]);
    let (ui, acts, _items) = wizard_window(&wizard, &ctx);
    tab(&ui, 1);
    press(&ui, &key(Key::Escape));
    assert_eq!(acts.borrow().last().map(|(id, _, _)| id.as_str()), Some("escape"));
}

fn the_history_window_is_walked_with_tab_and_enter_opens_a_dictation() {
    let (mut ctx, _) = ctx("keys-history");
    let history = cadent::history::History::open(&ctx.history_path()).unwrap();
    history.add("one", 1.0, "a.exe", "raw").unwrap();
    history.add("two", 1.0, "a.exe", "raw").unwrap();
    let mut view = HistoryView::default();
    view.act(&mut ctx, "rows", 0, "");
    start();
    let ui = HistoryWindow::new().unwrap();
    let items = Items::default();
    items.set(view.items(&ctx));
    ui.set_items(items.model());
    let acts: Acts = Rc::default();
    let log = acts.clone();
    ui.on_act(move |id, number, text| log.borrow_mut().push((id.to_string(), number, text.to_string())));
    ui.show().unwrap();
    activate(&ui);
    tab(&ui, 1);
    press(&ui, "t");
    assert_eq!(
        acts.borrow().last(),
        Some(&("search".to_string(), 0, "t".to_string()))
    );
    tab(&ui, 1);
    press(&ui, " ");
    assert_eq!(
        acts.borrow().last().map(|(id, _, _)| id.as_str()),
        Some("copy.raw")
    );
    tab(&ui, 3);
    press(&ui, &key(Key::DownArrow));
    press(&ui, &key(Key::Return));
    let seen: Vec<(String, i32)> = acts
        .borrow()
        .iter()
        .rev()
        .take(2)
        .map(|(id, n, _)| (id.clone(), *n))
        .collect();
    assert_eq!(
        seen,
        vec![("rows.open".to_string(), 0), ("rows".to_string(), 1)],
        "Down asks for the next row and Enter opens the row that is selected"
    );
}

#[test]
fn the_keyboard_reaches_and_works_every_control() {
    tab_reaches_every_control_on_the_general_page_in_reading_order();
    tab_reaches_every_control_on_the_hotkeys_page();
    tab_reaches_every_control_on_the_speech_page_with_advanced_open();
    tab_reaches_every_control_on_the_vocabulary_page();
    tab_reaches_every_control_on_the_overrides_page();
    tab_reaches_every_control_on_the_history_page();
    each_kind_of_control_answers_its_keys();
    a_chord_being_recorded_swallows_the_keys_and_escape_cancels();
    a_table_is_walked_with_the_arrows_and_delete_removes();
    a_text_box_commits_on_enter_and_the_filter_as_it_is_typed();
    ctrl_z_undoes_from_anywhere_on_the_page_and_escape_closes_a_modal();
    the_wizard_is_walked_with_tab_and_escape_asks_to_leave();
    the_history_window_is_walked_with_tab_and_enter_opens_a_dictation();
}
