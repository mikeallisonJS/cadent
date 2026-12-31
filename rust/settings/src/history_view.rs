//! The history window: search past dictations, copy the raw or the inserted
//! text, read a long one in full, delete one, delete all.

use crate::ctx::Ctx;
use crate::sys;
use crate::view::{self, Action, Item, Page, TableRow};
use cadent::history::{Entry, History};
use cadent::link::ToWindow;

pub const EMPTY_HISTORY: &str = "No dictations yet.";
pub const CONFIRM_PURGE: &str = "Delete every dictation from history? This cannot be undone.";
const LIMIT: usize = 100;
const PREVIEW_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq)]
enum Modal {
    Detail(Box<Entry>),
    ConfirmPurge,
}

#[derive(Debug, Default)]
pub struct HistoryView {
    query: String,
    selected: Option<i64>,
    modal: Option<Modal>,
}

impl HistoryView {
    fn entries(&self, ctx: &Ctx) -> Vec<Entry> {
        if !ctx.history_path().is_file() {
            return Vec::new();
        }
        History::open(&ctx.history_path())
            .and_then(|history| history.search(&self.query, LIMIT))
            .unwrap_or_default()
    }

    fn current(&self, ctx: &Ctx) -> Option<Entry> {
        let id = self.selected?;
        self.entries(ctx).into_iter().find(|entry| entry.id == id)
    }

    pub fn items(&self, ctx: &Ctx) -> Vec<Item> {
        let entries = self.entries(ctx);
        let selected = self
            .selected
            .and_then(|id| entries.iter().position(|entry| entry.id == id));
        let current = selected.map(|index| &entries[index]);
        let mut page = Page::new();
        page.add(view::input(
            "search",
            "Search dictations",
            &self.query,
            "Search dictations…",
            true,
        ));
        page.add(view::buttons(vec![
            Action::new("copy.raw", "Copy raw").enabled(current.is_some()),
            Action::new("copy.cleaned", "Copy cleaned")
                .enabled(current.is_some_and(|entry| !entry.cleaned_text.is_empty())),
            Action::stretch(),
            Action::new("delete", "Delete")
                .kind("danger")
                .enabled(current.is_some()),
            Action::new("delete.all", "Delete all…")
                .kind("danger")
                .enabled(!entries.is_empty()),
        ]));
        page.add(view::table(
            "rows",
            "Dictations",
            &[("When", 0.17), ("App", 0.15), ("Mode", 0.08), ("Text", 0.6)],
            entries
                .iter()
                .map(|entry| TableRow {
                    id: entry.id.to_string(),
                    cells: vec![
                        sys::local_stamp(entry.ts),
                        entry.app_name.clone(),
                        entry.mode.clone(),
                        view::preview(entry.inserted(), PREVIEW_CHARS),
                    ],
                })
                .collect(),
            selected,
            13,
        ));
        page.maybe(
            entries.is_empty() && self.query.is_empty(),
            view::text(EMPTY_HISTORY, "hint"),
        );
        page.items
    }

    /// The dictation being read in full, or the question before "delete all".
    pub fn modal(&self) -> (String, Vec<Item>) {
        match &self.modal {
            None => (String::new(), Vec::new()),
            Some(Modal::ConfirmPurge) => (
                "Delete all history".to_string(),
                vec![
                    view::text(CONFIRM_PURGE, "plain"),
                    view::space(view::GAP),
                    view::buttons(vec![
                        Action::stretch(),
                        Action::new("modal.close", "Cancel"),
                        Action::new("purge", "Delete all").kind("danger"),
                    ]),
                ],
            ),
            Some(Modal::Detail(entry)) => {
                let when = sys::local_stamp(entry.ts);
                let or_unknown = |text: &str| {
                    if text.is_empty() {
                        "?".to_string()
                    } else {
                        text.to_string()
                    }
                };
                let mut items = vec![
                    view::text(
                        &format!(
                            "{when} · {} · {} mode",
                            or_unknown(&entry.app_name),
                            or_unknown(&entry.mode)
                        ),
                        "",
                    ),
                    view::space(view::GAP),
                    view::buttons(vec![
                        Action::text("Raw transcript"),
                        Action::stretch(),
                        Action::new("detail.copy.raw", "Copy raw transcript"),
                    ]),
                    view::space(4),
                    view::area("detail.raw", "Raw transcript", &entry.raw_text, "", 5, true),
                ];
                if !entry.cleaned_text.is_empty() {
                    items.extend([
                        view::space(view::GAP),
                        view::buttons(vec![
                            Action::text("Inserted text"),
                            Action::stretch(),
                            Action::new("detail.copy.cleaned", "Copy inserted text"),
                        ]),
                        view::space(4),
                        view::area(
                            "detail.cleaned",
                            "Inserted text",
                            &entry.cleaned_text,
                            "",
                            5,
                            true,
                        ),
                    ]);
                }
                items.extend([
                    view::space(view::GAP),
                    view::buttons(vec![Action::stretch(), Action::new("modal.close", "Close")]),
                ]);
                (format!("Dictation {when}"), items)
            }
        }
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) {
        match id {
            "search" => self.query = text.to_string(),
            "rows" => {
                self.selected = self.entries(ctx).get(number as usize).map(|entry| entry.id);
            }
            "rows.open" => {
                self.selected = self.entries(ctx).get(number as usize).map(|entry| entry.id);
                self.modal = self.current(ctx).map(|entry| Modal::Detail(Box::new(entry)));
            }
            "copy.raw" => {
                if let Some(entry) = self.current(ctx) {
                    ctx.shell.copy(&entry.raw_text);
                }
            }
            "copy.cleaned" => {
                if let Some(entry) = self.current(ctx).filter(|entry| !entry.cleaned_text.is_empty()) {
                    ctx.shell.copy(&entry.cleaned_text);
                }
            }
            "detail.copy.raw" | "detail.copy.cleaned" => {
                if let Some(Modal::Detail(entry)) = &self.modal {
                    ctx.shell.copy(if id.ends_with("raw") {
                        &entry.raw_text
                    } else {
                        &entry.cleaned_text
                    });
                }
            }
            "delete" | "rows.remove" => {
                if let Some(entry) = self.current(ctx) {
                    let _ = History::open(&ctx.history_path()).and_then(|history| history.delete(entry.id));
                    self.selected = None;
                }
            }
            "delete.all" => {
                if !self.entries(ctx).is_empty() {
                    self.modal = Some(Modal::ConfirmPurge);
                }
            }
            "purge" => {
                if self.modal == Some(Modal::ConfirmPurge) {
                    let _ = History::open(&ctx.history_path()).and_then(|history| history.purge());
                    self.selected = None;
                    self.modal = None;
                }
            }
            "modal.close" | "escape" => self.modal = None,
            _ => {}
        }
    }

    pub fn told(&mut self, ctx: &mut Ctx, message: ToWindow) {
        if message == ToWindow::Changed {
            ctx.reload();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::testing::ctx;
    use crate::view::testing::{action, find, words};

    fn seeded(
        name: &str,
    ) -> (
        Ctx,
        std::rc::Rc<std::cell::RefCell<crate::ctx::testing::Log>>,
        History,
    ) {
        let (ctx, log) = ctx(name);
        let history = History::open(&ctx.history_path()).unwrap();
        history.add("the first one", 1.0, "code.exe", "raw").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let second = history
            .add("um the second one", 1.0, "slack.exe", "flow")
            .unwrap();
        history.set_cleaned(second, "The second one.").unwrap();
        (ctx, log, history)
    }

    #[test]
    fn an_empty_history_says_so_and_offers_nothing_to_do() {
        let (ctx, _) = ctx("history-empty");
        let items = HistoryView::default().items(&ctx);
        assert!(words(&items).contains(EMPTY_HISTORY));
        for id in ["copy.raw", "copy.cleaned", "delete", "delete.all"] {
            assert!(!action(&items, id).enabled, "{id}");
        }
        assert_eq!(find(&items, "search").placeholder, "Search dictations…");
        assert!(!ctx.history_path().exists());
    }

    #[test]
    fn dictations_are_listed_newest_first_with_when_where_and_how() {
        let (ctx, _, _) = seeded("history-list");
        let items = HistoryView::default().items(&ctx);
        let table = find(&items, "rows");
        assert_eq!(table.columns, vec!["When", "App", "Mode", "Text"]);
        assert_eq!(
            table.rows[0].cells[1..],
            [
                "slack.exe".to_string(),
                "flow".to_string(),
                "The second one.".to_string()
            ]
        );
        assert_eq!(table.rows[1].cells[3], "the first one");
        assert!(!words(&items).contains(EMPTY_HISTORY));
        assert!(action(&items, "delete.all").enabled);
        assert!(!action(&items, "delete").enabled);
    }

    #[test]
    fn the_buttons_follow_the_selected_row() {
        let (mut ctx, log, _) = seeded("history-copy");
        let mut view = HistoryView::default();
        view.act(&mut ctx, "rows", 1, "");
        let items = view.items(&ctx);
        assert!(action(&items, "copy.raw").enabled && action(&items, "delete").enabled);
        assert!(
            !action(&items, "copy.cleaned").enabled,
            "nothing was cleaned for this one"
        );
        view.act(&mut ctx, "copy.cleaned", 0, "");
        view.act(&mut ctx, "copy.raw", 0, "");
        view.act(&mut ctx, "rows", 0, "");
        assert!(action(&view.items(&ctx), "copy.cleaned").enabled);
        view.act(&mut ctx, "copy.raw", 0, "");
        view.act(&mut ctx, "copy.cleaned", 0, "");
        assert_eq!(
            log.borrow().copied,
            vec!["the first one", "um the second one", "The second one."]
        );
    }

    #[test]
    fn search_looks_in_the_raw_and_the_inserted_text() {
        let (mut ctx, _, _) = seeded("history-search");
        let mut view = HistoryView::default();
        view.act(&mut ctx, "search", 0, "um the");
        assert_eq!(find(&view.items(&ctx), "rows").rows.len(), 1);
        view.act(&mut ctx, "search", 0, "second one.");
        assert_eq!(find(&view.items(&ctx), "rows").rows.len(), 1);
        view.act(&mut ctx, "search", 0, "zebra");
        let items = view.items(&ctx);
        assert!(find(&items, "rows").rows.is_empty());
        assert!(
            !words(&items).contains(EMPTY_HISTORY),
            "no matches is not an empty history"
        );
    }

    #[test]
    fn one_dictation_is_deleted_and_the_rest_stay() {
        let (mut ctx, _, history) = seeded("history-delete");
        let mut view = HistoryView::default();
        view.act(&mut ctx, "rows", 0, "");
        view.act(&mut ctx, "delete", 0, "");
        let left = history.search("", 100).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].raw_text, "the first one");
        assert!(!action(&view.items(&ctx), "delete").enabled);
        view.act(&mut ctx, "rows", 0, "");
        view.act(&mut ctx, "rows.remove", 0, "");
        assert!(history.search("", 100).unwrap().is_empty());
    }

    #[test]
    fn delete_all_asks_first_and_cancel_deletes_nothing() {
        let (mut ctx, _, history) = seeded("history-purge");
        let mut view = HistoryView::default();
        view.act(&mut ctx, "purge", 0, "");
        assert_eq!(
            history.search("", 100).unwrap().len(),
            2,
            "nothing without the question"
        );
        view.act(&mut ctx, "delete.all", 0, "");
        let (title, items) = view.modal();
        assert_eq!(title, "Delete all history");
        assert!(words(&items).contains(CONFIRM_PURGE));
        view.act(&mut ctx, "modal.close", 0, "");
        assert!(view.modal().1.is_empty());
        assert_eq!(history.search("", 100).unwrap().len(), 2);
        view.act(&mut ctx, "delete.all", 0, "");
        view.act(&mut ctx, "purge", 0, "");
        assert!(history.search("", 100).unwrap().is_empty());
        assert!(view.modal().1.is_empty());
        assert!(words(&view.items(&ctx)).contains(EMPTY_HISTORY));
    }

    #[test]
    fn opening_a_dictation_shows_both_texts_in_full_each_with_a_copy() {
        let (mut ctx, log, _) = seeded("history-detail");
        let mut view = HistoryView::default();
        view.act(&mut ctx, "rows.open", 0, "");
        let (title, items) = view.modal();
        assert!(title.starts_with("Dictation 20"), "{title}");
        let said = words(&items);
        assert!(said.contains("· slack.exe · flow mode"));
        assert_eq!(find(&items, "detail.raw").value, "um the second one");
        assert_eq!(find(&items, "detail.cleaned").value, "The second one.");
        assert!(
            find(&items, "detail.raw").checked,
            "the text can be read and not changed"
        );
        view.act(&mut ctx, "detail.copy.raw", 0, "");
        view.act(&mut ctx, "detail.copy.cleaned", 0, "");
        assert_eq!(log.borrow().copied, vec!["um the second one", "The second one."]);
        view.act(&mut ctx, "escape", 0, "");
        assert!(view.modal().1.is_empty());
        view.act(&mut ctx, "rows.open", 1, "");
        let (_, items) = view.modal();
        assert!(!words(&items).contains("Inserted text"));
        assert!(words(&items).contains("· code.exe · raw mode"));
    }
}
