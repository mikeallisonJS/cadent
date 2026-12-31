//! PRIVACY ▸ History: how long dictations are kept, next to the dictations
//! that setting governs.

use crate::ctx::Ctx;
use crate::sys;
use crate::view::{self, preview, row, Action, Choice, Item, Page, TableRow};
use cadent::history::{Entry, History};
use serde_json::json;

pub const RECENT_ROWS: usize = 25;
pub const EMPTY: &str = "No dictations yet.";

fn retention_choices(configured: u64) -> Vec<Choice> {
    let mut choices: Vec<Choice> = [
        (0, "Keep forever"),
        (7, "7 days"),
        (30, "30 days"),
        (90, "90 days"),
        (365, "1 year"),
    ]
    .iter()
    .map(|(days, caption)| Choice::plain(&days.to_string(), caption))
    .collect();
    if !choices
        .iter()
        .any(|choice| choice.value == configured.to_string())
    {
        choices.push(Choice::plain(
            &configured.to_string(),
            &format!("{configured} days"),
        ));
    }
    choices
}

#[derive(Debug, Default)]
pub struct Recent {
    selected: Option<i64>,
}

impl Recent {
    fn entries(ctx: &Ctx) -> Vec<Entry> {
        if !ctx.history_path().is_file() {
            return Vec::new();
        }
        History::open(&ctx.history_path())
            .and_then(|history| history.search("", RECENT_ROWS))
            .unwrap_or_default()
    }

    pub fn build(&self, ctx: &Ctx) -> Vec<Item> {
        let mut page = Page::new();
        page.add(view::title("History"));
        let days = ctx.config.history_retention_days;
        page.card(vec![(
            true,
            row("history_retention_days", "Keep dictations for")
                .desc("Older transcripts are deleted the next time Cadent starts, and now")
                .combo(retention_choices(days), &days.to_string()),
        )]);
        page.gap(view::GAP);
        page.add(view::caps("Recent dictations"));
        let entries = Recent::entries(ctx);
        let selected = self
            .selected
            .and_then(|id| entries.iter().position(|entry| entry.id == id));
        page.add(view::table(
            "recent",
            "Recent dictations",
            &[("When", 0.22), ("App", 0.2), ("Text", 0.58)],
            entries
                .iter()
                .map(|entry| TableRow {
                    id: entry.id.to_string(),
                    cells: vec![
                        sys::local_stamp(entry.ts),
                        entry.app_name.clone(),
                        preview(entry.inserted(), 90),
                    ],
                })
                .collect(),
            selected,
            10,
        ));
        page.maybe(entries.is_empty(), view::text(EMPTY, "hint"));
        page.add(view::buttons(vec![
            Action::stretch(),
            Action::new("copy", "Copy").enabled(selected.is_some()),
        ]));
        page.items
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, _text: &str) -> bool {
        match id {
            "history_retention_days" => {
                let choices = retention_choices(ctx.config.history_retention_days);
                let Some(days) = choices
                    .get(number as usize)
                    .and_then(|choice| choice.value.parse::<u64>().ok())
                else {
                    return true;
                };
                if days != ctx.config.history_retention_days {
                    if ctx.history_path().is_file() {
                        let _ = History::open(&ctx.history_path()).and_then(|history| history.prune(days));
                    }
                    ctx.set(&[("history_retention_days", json!(days))]);
                }
            }
            "recent" => {
                self.selected = Recent::entries(ctx).get(number as usize).map(|entry| entry.id);
            }
            "recent.sort" | "recent.remove" => {}
            "copy" | "recent.open" => {
                let entries = Recent::entries(ctx);
                if let Some(entry) = self
                    .selected
                    .and_then(|id| entries.iter().find(|entry| entry.id == id))
                {
                    ctx.shell.copy(entry.inserted());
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
    use crate::ctx::testing::{ctx, raw_config};
    use crate::view::testing::{action, find, words};

    #[test]
    fn the_page_reads_as_todays_does() {
        let (ctx, _) = ctx("recent-copy");
        let items = Recent::default().build(&ctx);
        let said = words(&items);
        for expected in [
            "History",
            "Keep dictations for",
            "Older transcripts are deleted the next time Cadent starts, and now",
            "RECENT DICTATIONS",
            EMPTY,
            "Copy",
        ] {
            assert!(said.contains(expected), "missing {expected:?}");
        }
        let titles: Vec<&str> = find(&items, "history_retention_days")
            .choices
            .iter()
            .map(|c| c.title.as_str())
            .collect();
        assert_eq!(
            titles,
            vec!["Keep forever", "7 days", "30 days", "90 days", "1 year"]
        );
        assert!(!action(&items, "copy").enabled);
        assert!(!ctx.history_path().exists(), "looking does not create the file");
    }

    #[test]
    fn a_retention_set_by_hand_gets_a_row_of_its_own() {
        let (mut ctx, _) = ctx("recent-custom");
        ctx.set(&[("history_retention_days", json!(14))]);
        let items = Recent::default().build(&ctx);
        let combo = find(&items, "history_retention_days");
        assert_eq!(combo.choices.len(), 6);
        assert_eq!(combo.choices[5].title, "14 days");
        assert_eq!(combo.chosen(), "14");
    }

    #[test]
    fn the_newest_dictations_are_listed_with_what_was_inserted() {
        let (mut ctx, log) = ctx("recent-list");
        let history = History::open(&ctx.history_path()).unwrap();
        history.add("first raw", 1.0, "code.exe", "raw").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let second = history.add("um second", 1.0, "slack.exe", "flow").unwrap();
        history.set_cleaned(second, "Second.").unwrap();
        let mut pane = Recent::default();
        let items = pane.build(&ctx);
        let rows = &find(&items, "recent").rows;
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].cells[1..],
            ["slack.exe".to_string(), "Second.".to_string()]
        );
        assert_eq!(rows[0].cells[0].len(), 16);
        assert!(!words(&items).contains(EMPTY));
        pane.act(&mut ctx, "recent", 0, "");
        assert!(action(&pane.build(&ctx), "copy").enabled);
        pane.act(&mut ctx, "copy", 0, "");
        pane.act(&mut ctx, "recent", 1, "");
        pane.act(&mut ctx, "recent.open", 0, "");
        assert_eq!(log.borrow().copied, vec!["Second.", "first raw"]);
    }

    #[test]
    fn only_the_most_recent_rows_are_shown() {
        let (ctx, _) = ctx("recent-cap");
        let history = History::open(&ctx.history_path()).unwrap();
        for n in 0..RECENT_ROWS + 5 {
            history
                .add(&format!("dictation {n}"), 1.0, "a.exe", "raw")
                .unwrap();
        }
        assert_eq!(
            find(&Recent::default().build(&ctx), "recent").rows.len(),
            RECENT_ROWS
        );
    }

    #[test]
    fn a_shorter_retention_is_written_and_applied_now() {
        let (mut ctx, log) = ctx("recent-prune");
        let history = History::open(&ctx.history_path()).unwrap();
        history.add("fresh", 1.0, "a.exe", "raw").unwrap();
        let conn = rusqlite_free_old_row(&ctx);
        assert_eq!(conn, 2);
        let mut pane = Recent::default();
        pane.act(&mut ctx, "history_retention_days", 1, "");
        assert_eq!(raw_config(&ctx)["history_retention_days"], json!(7));
        assert_eq!(history.search("", 100).unwrap().len(), 1);
        assert_eq!(log.borrow().told.len(), 1);
        pane.act(&mut ctx, "history_retention_days", 1, "");
        assert_eq!(log.borrow().told.len(), 1, "the same choice again writes nothing");
    }

    /// Put a row from last year beside the fresh one, by rewriting a row's
    /// time through the history file's own search and a second insert.
    fn rusqlite_free_old_row(ctx: &Ctx) -> usize {
        let history = History::open(&ctx.history_path()).unwrap();
        history.add("old", 1.0, "a.exe", "raw").unwrap();
        cadent::history::testing::age_newest(&ctx.history_path(), 400.0 * 86_400.0);
        history.search("", 100).unwrap().len()
    }
}
