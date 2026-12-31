//! WORKSPACE ▸ Hotkeys: the two chords, how the dictation chord behaves, and
//! the shortest hold that counts.
//!
//! A chord is recorded from the resident process's own hotkey tap, not from
//! the window's key events: the tap is what will have to recognise the chord
//! afterwards, it tells left from right, and it hears the Windows key.

use crate::ctx::Ctx;
use crate::view::{self, row, Choice, Item, Page};
use cadent::facts::{describe_combo, Os, CONSOLE_CHORD_NOTE};
use cadent::link::ToResident;
use cadent::recorder::Recorder;
use serde_json::json;

pub const HOTKEYS_HINT: &str = "The hotkey listener restarts when you change this";
pub const PRESS_YOUR_KEYS: &str = "Press your keys…";
pub const RECORDING_HINT: &str = "Release to set, Escape to cancel";
pub const NOT_RUNNING: &str = "Start Cadent to record a hotkey here.";
pub const CONFIG_NOTE: &str = "Your config.json names a chord a desktop shortcut can't use, so Cadent is asking for its default this session. The file is left as it is.";

/// Escape as the tap reports it: a keysym, or on Windows the virtual-key
/// code with the marker the key table gives a key it has no name for.
const ESCAPE: [u32; 2] = [0xFF1B, 0x0200_001B];

fn modes() -> Vec<Choice> {
    vec![
        Choice::plain("hold", "Hold to dictate"),
        Choice::plain("toggle", "Tap to start / tap to stop"),
        Choice::plain("tap_or_hold", "Tap or hold"),
    ]
}

#[derive(Debug, Default)]
pub struct Hotkeys {
    /// The field being recorded: `hotkey` or `cleanup_hotkey`.
    recording: Option<&'static str>,
    recorder: Recorder,
    pub sided: bool,
    pub problem: String,
}

fn field(id: &str) -> Option<&'static str> {
    match id {
        "hotkey" => Some("hotkey"),
        "cleanup_hotkey" => Some("cleanup_hotkey"),
        _ => None,
    }
}

impl Hotkeys {
    #[cfg(test)]
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    fn stored(ctx: &Ctx, field: &str) -> String {
        if field == "hotkey" {
            ctx.config.hotkey.clone()
        } else {
            ctx.config.cleanup_hotkey.clone()
        }
    }

    /// A chord that never reaches an app on this OS, so recording it is
    /// refused and a stored one is pointed out.
    fn kept_by_the_os(ctx: &Ctx, chord: &str) -> bool {
        ctx.facts.os == Os::Linux && cadent::keys::switches_console(chord)
    }

    /// The chord this run listens for: the stored one, unless the desktop
    /// needs a key and the stored one has none.
    fn runnable(ctx: &Ctx, field: &str) -> String {
        let stored = Hotkeys::stored(ctx, field);
        if ctx.facts.chords_need_key
            && (cadent::keys::is_modifier_only(&stored) || cadent::keys::switches_console(&stored))
        {
            if field == "hotkey" {
                ctx.facts.default_combo.to_string()
            } else {
                ctx.facts.default_cleanup_combo.to_string()
            }
        } else {
            stored
        }
    }

    fn chord_row(&self, ctx: &Ctx, field: &'static str, title: &str, desc: &str) -> Item {
        let captions = ctx.facts.modifier_captions;
        let base = row(field, title).desc(desc);
        if ctx.facts.hotkey_note.is_some() {
            let shown = if ctx.facts.hotkey_available {
                describe_combo(&Hotkeys::runnable(ctx, field), captions)
            } else {
                "Off".to_string()
            };
            let mut owned = base;
            owned.control = "label".into();
            owned.value = shown;
            return owned;
        }
        let label = if self.recording == Some(field) {
            PRESS_YOUR_KEYS.to_string()
        } else {
            describe_combo(&Hotkeys::stored(ctx, field), captions)
        };
        let mut chord = base.hint(HOTKEYS_HINT).chord(&label).disabled(!ctx.linked);
        chord.checked = self.recording == Some(field);
        chord
    }

    pub fn build(&self, ctx: &Ctx) -> Vec<Item> {
        let facts = &ctx.facts;
        let mut page = Page::new();
        page.add(view::title("Hotkeys"));
        page.maybe(
            facts.hotkey_note.is_some(),
            view::text(facts.hotkey_note.unwrap_or(""), ""),
        );
        let gave_way = ["hotkey", "cleanup_hotkey"]
            .iter()
            .any(|field| Hotkeys::runnable(ctx, field) != Hotkeys::stored(ctx, field));
        page.maybe(
            facts.hotkey_note.is_some() && facts.hotkey_available && gave_way,
            view::text(CONFIG_NOTE, "hint"),
        );
        let win = facts
            .modifier_captions
            .iter()
            .find(|(name, _)| *name == "cmd")
            .map(|(_, word)| *word)
            .unwrap_or("Win");
        page.card(vec![
            (
                true,
                self.chord_row(
                    ctx,
                    "hotkey",
                    "Dictation hotkey",
                    "Click, then press the keys you'll tap or hold to dictate",
                ),
            ),
            (
                true,
                row("hotkey_mode", "Hotkey mode")
                    .desc("Held, tapped, or either: a tap latches, a hold releases")
                    .hint(HOTKEYS_HINT)
                    .combo(modes(), &ctx.config.hotkey_mode),
            ),
            (
                true,
                self.chord_row(
                    ctx,
                    "cleanup_hotkey",
                    "Cleanup hotkey",
                    "Click, then tap the keys that turn cleanup on or off",
                ),
            ),
            (
                true,
                row("sided", "Tell left from right")
                    .desc(&format!(
                        "Record the side you press — Right Ctrl rather than either Ctrl, Left {win} rather than either {win}"
                    ))
                    .check(self.sided),
            ),
            (
                true,
                row("min_hold_ms", "Minimum hold")
                    .desc("Shorter presses are discarded rather than dictated")
                    .hint(HOTKEYS_HINT)
                    .spin(ctx.config.min_hold_ms as i32, 0, 2000, 50, " ms"),
            ),
        ]);
        page.maybe(self.recording.is_some(), view::text(RECORDING_HINT, "hint"));
        page.maybe(
            !ctx.linked && facts.hotkey_note.is_none(),
            view::text(NOT_RUNNING, "hint"),
        );
        page.maybe(!self.problem.is_empty(), view::text(&self.problem, "danger"));
        let never_fires = facts.hotkey_note.is_none()
            && ["hotkey", "cleanup_hotkey"]
                .iter()
                .any(|field| Hotkeys::kept_by_the_os(ctx, &Hotkeys::stored(ctx, field)));
        page.maybe(
            never_fires && self.problem.is_empty(),
            view::text(CONSOLE_CHORD_NOTE, "danger"),
        );
        page.items
    }

    fn begin(&mut self, ctx: &mut Ctx, field: &'static str) {
        self.problem.clear();
        self.recording = Some(field);
        self.recorder = Recorder::new(self.sided);
        ctx.shell.tell(ToResident::Capture { on: true });
    }

    /// Stop recording and change nothing.
    pub fn cancel(&mut self, ctx: &mut Ctx) {
        if self.recording.take().is_some() {
            ctx.shell.tell(ToResident::Capture { on: false });
        }
    }

    /// A key from the hotkey tap. True when the page has to be drawn again.
    pub fn key(&mut self, ctx: &mut Ctx, keysym: u32, down: bool) -> bool {
        let Some(field) = self.recording else {
            return false;
        };
        if ESCAPE.contains(&keysym) {
            self.cancel(ctx);
            return true;
        }
        let Some(answer) = self.recorder.on_event(keysym, down) else {
            return false;
        };
        self.recording = None;
        ctx.shell.tell(ToResident::Capture { on: false });
        match answer {
            Ok(chord) if Hotkeys::kept_by_the_os(ctx, &chord) => {
                self.problem = CONSOLE_CHORD_NOTE.to_string()
            }
            Ok(chord) => {
                if chord != Hotkeys::stored(ctx, field) {
                    ctx.set(&[(field, json!(chord))]);
                }
            }
            Err(problem) => self.problem = problem.to_string(),
        }
        true
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, _text: &str) -> bool {
        if let Some(field) = field(id) {
            if ctx.facts.hotkey_note.is_some() || !ctx.linked {
                return true;
            }
            if self.recording == Some(field) {
                self.cancel(ctx);
            } else {
                self.cancel(ctx);
                self.begin(ctx, field);
            }
            return true;
        }
        match id {
            "hotkey.blur" | "cleanup_hotkey.blur" => {
                if self.recording == field(id.trim_end_matches(".blur")) {
                    self.cancel(ctx);
                }
            }
            "hotkey.escape" | "cleanup_hotkey.escape" => self.cancel(ctx),
            "hotkey_mode" => {
                if let Some(mode) = modes().get(number as usize) {
                    ctx.set(&[("hotkey_mode", json!(mode.value))]);
                }
            }
            "sided" => self.sided = number != 0,
            "min_hold_ms" => {
                if number as u64 != ctx.config.min_hold_ms {
                    ctx.set(&[("min_hold_ms", json!(number.clamp(0, 2000)))]);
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
    use crate::view::testing::{find, words};
    use cadent::facts::{Os, Session, HOTKEY_OWNED_NOTE, HOTKEY_UNAVAILABLE_NOTE};
    use cadent::keys::{XK_ALT_L, XK_CONTROL_L, XK_CONTROL_R, XK_F1, XK_SUPER_L};
    use cadent::platform::Tier;
    use cadent::recorder::{LONE_KEY, TWO_KEYS, UNKNOWN_KEY};

    fn press(pane: &mut Hotkeys, ctx: &mut Ctx, keys: &[u32]) {
        for key in keys {
            pane.key(ctx, *key, true);
        }
        for key in keys.iter().rev() {
            pane.key(ctx, *key, false);
        }
    }

    #[test]
    fn the_page_reads_as_todays_does() {
        let (ctx, _) = ctx("hotkeys-copy");
        let said = words(&Hotkeys::default().build(&ctx));
        for expected in [
            "Hotkeys",
            "Dictation hotkey",
            "Click, then press the keys you'll tap or hold to dictate",
            "Hotkey mode",
            "Held, tapped, or either: a tap latches, a hold releases",
            "Cleanup hotkey",
            "Click, then tap the keys that turn cleanup on or off",
            "Tell left from right",
            "Record the side you press — Right Ctrl rather than either Ctrl, Left Win rather than either Win",
            "Minimum hold",
            "Shorter presses are discarded rather than dictated",
            HOTKEYS_HINT,
            "Ctrl+Win",
            "Ctrl+Shift+Alt",
        ] {
            assert!(said.contains(expected), "missing {expected:?}");
        }
    }

    #[test]
    fn a_chord_is_shown_in_the_platforms_words() {
        let (mac, _) = ctx_on("hotkeys-mac", Os::Mac, Session::whole());
        let items = Hotkeys::default().build(&mac);
        assert_eq!(find(&items, "hotkey").value, "Ctrl+Cmd");
        assert_eq!(find(&items, "cleanup_hotkey").value, "Ctrl+Shift+Option");
        assert!(find(&items, "sided")
            .desc
            .contains("Left Cmd rather than either Cmd"));
    }

    #[test]
    fn recording_takes_the_taps_keys_and_writes_what_they_spell() {
        let (mut ctx, log) = ctx("hotkeys-record");
        let mut pane = Hotkeys::default();
        assert!(pane.act(&mut ctx, "hotkey", 0, ""));
        assert!(pane.recording());
        assert_eq!(find(&pane.build(&ctx), "hotkey").value, PRESS_YOUR_KEYS);
        assert!(words(&pane.build(&ctx)).contains(RECORDING_HINT));
        press(&mut pane, &mut ctx, &[XK_ALT_L, XK_CONTROL_L, XK_F1 + 8]);
        assert!(!pane.recording());
        assert_eq!(ctx.config.hotkey, "<ctrl>+<alt>+f9");
        assert_eq!(raw_config(&ctx)["hotkey"], json!("<ctrl>+<alt>+f9"));
        assert_eq!(find(&pane.build(&ctx), "hotkey").value, "Ctrl+Alt+F9");
        assert_eq!(
            log.borrow().told,
            vec![
                ToResident::Capture { on: true },
                ToResident::Capture { on: false },
                ToResident::Changed
            ]
        );
    }

    #[test]
    fn the_cleanup_chord_is_recorded_into_its_own_field() {
        let (mut ctx, _) = ctx("hotkeys-cleanup");
        let mut pane = Hotkeys::default();
        pane.act(&mut ctx, "cleanup_hotkey", 0, "");
        press(&mut pane, &mut ctx, &[XK_CONTROL_L, XK_ALT_L, XK_F1 + 9]);
        assert_eq!(ctx.config.cleanup_hotkey, "<ctrl>+<alt>+f10");
        assert_eq!(ctx.config.hotkey, "<ctrl>+<cmd>");
    }

    #[test]
    fn sides_are_kept_only_when_asked_for() {
        let (mut ctx, _) = ctx("hotkeys-sided");
        let mut pane = Hotkeys::default();
        pane.act(&mut ctx, "sided", 1, "");
        assert!(find(&pane.build(&ctx), "sided").checked);
        pane.act(&mut ctx, "hotkey", 0, "");
        press(&mut pane, &mut ctx, &[XK_CONTROL_R, XK_SUPER_L]);
        assert_eq!(ctx.config.hotkey, "<rctrl>+<lcmd>");
        assert_eq!(find(&pane.build(&ctx), "hotkey").value, "Right Ctrl+Left Win");
    }

    #[test]
    fn keys_that_cannot_be_a_chord_say_why_and_change_nothing() {
        for (keys, problem) in [
            (vec!['a' as u32], LONE_KEY),
            (vec![XK_CONTROL_L, 'a' as u32, 'b' as u32], TWO_KEYS),
            (vec![XK_CONTROL_L, 0xFF50], UNKNOWN_KEY),
        ] {
            let (mut ctx, log) = ctx("hotkeys-problem");
            let mut pane = Hotkeys::default();
            pane.act(&mut ctx, "hotkey", 0, "");
            press(&mut pane, &mut ctx, &keys);
            assert!(!pane.recording());
            assert!(words(&pane.build(&ctx)).contains(problem));
            assert_eq!(ctx.config.hotkey, "<ctrl>+<cmd>");
            assert!(!log.borrow().told.contains(&ToResident::Changed));
        }
    }

    #[test]
    fn a_problem_clears_when_recording_starts_again() {
        let (mut ctx, _) = ctx("hotkeys-clear");
        let mut pane = Hotkeys::default();
        pane.act(&mut ctx, "hotkey", 0, "");
        press(&mut pane, &mut ctx, &['a' as u32]);
        pane.act(&mut ctx, "hotkey", 0, "");
        assert!(!words(&pane.build(&ctx)).contains(LONE_KEY));
    }

    #[test]
    fn escape_a_second_click_and_leaving_the_button_all_cancel() {
        for cancel in ["escape-key", "click", "blur", "escape"] {
            let (mut ctx, log) = ctx("hotkeys-cancel");
            let mut pane = Hotkeys::default();
            pane.act(&mut ctx, "hotkey", 0, "");
            pane.key(&mut ctx, XK_CONTROL_L, true);
            match cancel {
                "escape-key" => {
                    pane.key(&mut ctx, 0x0200_001B, true);
                }
                "click" => {
                    pane.act(&mut ctx, "hotkey", 0, "");
                }
                "blur" => {
                    pane.act(&mut ctx, "hotkey.blur", 0, "");
                }
                _ => {
                    pane.act(&mut ctx, "hotkey.escape", 0, "");
                }
            }
            assert!(!pane.recording(), "{cancel}");
            assert_eq!(ctx.config.hotkey, "<ctrl>+<cmd>");
            assert_eq!(
                log.borrow().told,
                vec![
                    ToResident::Capture { on: true },
                    ToResident::Capture { on: false }
                ],
                "{cancel}"
            );
            assert_eq!(find(&pane.build(&ctx), "hotkey").value, "Ctrl+Win");
        }
    }

    #[test]
    fn leaving_the_other_button_does_not_cancel_this_recording() {
        let (mut ctx, _) = ctx("hotkeys-otherblur");
        let mut pane = Hotkeys::default();
        pane.act(&mut ctx, "hotkey", 0, "");
        pane.act(&mut ctx, "cleanup_hotkey.blur", 0, "");
        assert!(pane.recording());
    }

    #[test]
    fn recording_the_chord_already_set_writes_nothing() {
        let (mut ctx, log) = ctx("hotkeys-same");
        let mut pane = Hotkeys::default();
        pane.act(&mut ctx, "hotkey", 0, "");
        press(&mut pane, &mut ctx, &[XK_CONTROL_L, XK_SUPER_L]);
        assert!(!log.borrow().told.contains(&ToResident::Changed));
    }

    #[test]
    fn a_key_with_nothing_recording_is_ignored() {
        let (mut ctx, log) = ctx("hotkeys-idle");
        let mut pane = Hotkeys::default();
        assert!(!pane.key(&mut ctx, XK_CONTROL_L, true));
        assert!(log.borrow().told.is_empty());
    }

    #[test]
    fn mode_and_minimum_hold_are_written_as_they_change() {
        let (mut ctx, _) = ctx("hotkeys-mode");
        let mut pane = Hotkeys::default();
        assert_eq!(find(&pane.build(&ctx), "hotkey_mode").chosen(), "tap_or_hold");
        pane.act(&mut ctx, "hotkey_mode", 0, "");
        pane.act(&mut ctx, "min_hold_ms", 350, "");
        assert_eq!(raw_config(&ctx)["hotkey_mode"], json!("hold"));
        assert_eq!(raw_config(&ctx)["min_hold_ms"], json!(350));
        let spin = pane.build(&ctx);
        let spin = find(&spin, "min_hold_ms");
        assert_eq!(
            (spin.number, spin.minimum, spin.maximum, spin.step),
            (350, 0, 2000, 50)
        );
        assert_eq!(spin.suffix, " ms");
    }

    #[test]
    fn where_the_desktop_owns_the_shortcut_the_chord_is_shown_and_cannot_be_recorded() {
        let session = Session {
            tier: Tier::Portal,
            hotkey_available: true,
            paste_available: true,
            desktop_name: None,
            names_focused_app: true,
            tray_available: true,
        };
        let (mut ctx, log) = ctx_on("hotkeys-portal", Os::Linux, session);
        let mut pane = Hotkeys::default();
        let items = pane.build(&ctx);
        assert!(words(&items).contains(HOTKEY_OWNED_NOTE));
        assert!(words(&items).contains(CONFIG_NOTE));
        assert_eq!(find(&items, "hotkey").control, "label");
        assert_eq!(find(&items, "hotkey").value, "Ctrl+Super+Space");
        assert_eq!(find(&items, "cleanup_hotkey").value, "Ctrl+Super+C");
        pane.act(&mut ctx, "hotkey", 0, "");
        assert!(!pane.recording());
        assert!(log.borrow().told.is_empty());
    }

    #[test]
    fn a_chord_linux_keeps_for_consoles_is_refused_there_and_recorded_elsewhere() {
        let keys = [XK_CONTROL_L, XK_ALT_L, XK_F1 + 8];
        let (mut linux, log) = ctx_on("hotkeys-console-linux", Os::Linux, Session::whole());
        let mut pane = Hotkeys::default();
        pane.act(&mut linux, "hotkey", 0, "");
        press(&mut pane, &mut linux, &keys);
        assert!(!pane.recording());
        assert!(words(&pane.build(&linux)).contains(CONSOLE_CHORD_NOTE));
        assert_eq!(linux.config.hotkey, "<ctrl>+<cmd>");
        assert!(!log.borrow().told.contains(&ToResident::Changed));
        pane.act(&mut linux, "hotkey", 0, "");
        assert!(!words(&pane.build(&linux)).contains(CONSOLE_CHORD_NOTE));

        let (mut windows, _) = ctx("hotkeys-console-windows");
        let mut pane = Hotkeys::default();
        pane.act(&mut windows, "hotkey", 0, "");
        press(&mut pane, &mut windows, &keys);
        assert_eq!(windows.config.hotkey, "<ctrl>+<alt>+f9");
        assert!(!words(&pane.build(&windows)).contains(CONSOLE_CHORD_NOTE));
    }

    #[test]
    fn a_stored_console_chord_is_pointed_out_or_gives_way_by_tier() {
        let (mut whole, _) = ctx_on("hotkeys-console-stored", Os::Linux, Session::whole());
        whole.set(&[("cleanup_hotkey", json!("<ctrl>+<alt>+f2"))]);
        let pane = Hotkeys::default();
        assert!(words(&pane.build(&whole)).contains(CONSOLE_CHORD_NOTE));

        let session = Session {
            tier: Tier::Portal,
            hotkey_available: true,
            paste_available: true,
            desktop_name: None,
            names_focused_app: true,
            tray_available: true,
        };
        let (mut portal, _) = ctx_on("hotkeys-console-portal", Os::Linux, session);
        portal.set(&[("hotkey", json!("<ctrl>+<alt>+f9"))]);
        let items = pane.build(&portal);
        assert_eq!(find(&items, "hotkey").value, "Ctrl+Super+Space");
        assert!(words(&items).contains(CONFIG_NOTE));
        assert!(!words(&items).contains(CONSOLE_CHORD_NOTE));
    }

    #[test]
    fn where_no_shortcut_can_be_had_the_chords_read_off() {
        let session = Session {
            tier: Tier::Reduced,
            hotkey_available: false,
            paste_available: true,
            desktop_name: None,
            names_focused_app: true,
            tray_available: true,
        };
        let (ctx, _) = ctx_on("hotkeys-off", Os::Linux, session);
        let items = Hotkeys::default().build(&ctx);
        assert!(words(&items).contains(HOTKEY_UNAVAILABLE_NOTE));
        assert!(!words(&items).contains(CONFIG_NOTE));
        assert_eq!(find(&items, "hotkey").value, "Off");
    }

    #[test]
    fn with_no_resident_process_a_chord_cannot_be_recorded_and_the_page_says_so() {
        let (mut ctx, log) = ctx("hotkeys-alone");
        ctx.linked = false;
        let mut pane = Hotkeys::default();
        let items = pane.build(&ctx);
        assert!(!find(&items, "hotkey").enabled);
        assert!(words(&items).contains(NOT_RUNNING));
        pane.act(&mut ctx, "hotkey", 0, "");
        assert!(!pane.recording());
        assert!(log.borrow().told.is_empty());
    }
}
