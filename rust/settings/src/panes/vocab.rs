//! TEXT ▸ Vocabulary & snippets.
//!
//! The pane is how people work; the files stay valid, editable by hand and
//! read again for every dictation. So writing a file is applying it, a write
//! happens when a box is committed and never for a blank row, each write
//! changes one row against what is on disk now, and nothing is refused: two
//! terms that collide are both written and the pane says so.

use crate::ctx::Ctx;
use crate::view::{self, counted, preview, row, Action, Item, Page, TableRow};
use cadent::{jsonstore, snippets, vocabulary};

pub const EMPTY_VOCABULARY: &str = "No terms. Add a word Cadent keeps mishearing — a name, an acronym, a product — with what it hears instead, and it gets fixed in every transcript.";
pub const EMPTY_SNIPPETS: &str = "No snippets. Say a short trigger phrase and Cadent types the whole thing instead — an address, a sign-off, anything you retype often.";
pub const ORDER_NOTE: &str =
    "Order is priority: terms higher in the list are hinted to the speech model first.";
pub const SORTED_NOTE: &str = "Sorted for reading. Order on disk — which is hint priority — is unchanged; click the heading again to go back to it.";
pub const REPLACEMENT_PLACEHOLDER: &str = "Say a trigger phrase and Cadent types this instead.";

#[derive(Debug, Clone, PartialEq)]
enum Undo {
    Term {
        term: String,
        aliases: Vec<String>,
        order: Vec<String>,
    },
    Snippet {
        trigger: String,
        replacement: String,
    },
}

#[derive(Debug, Default)]
pub struct Vocab {
    filter: String,
    /// The term that is selected, by name.
    selected: Option<String>,
    /// A new term is being typed and is not in the file yet.
    adding: bool,
    /// The column the view is sorted by, and whether upwards.
    sort: Option<(usize, bool)>,
    trigger: Option<String>,
    undo: Option<(String, Undo)>,
}

fn aliases_of(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|alias| !alias.is_empty())
        .map(str::to_string)
        .collect()
}

fn unreadable(warning: &Option<String>) -> bool {
    warning.as_ref().is_some_and(|w| w.contains("not valid JSON"))
}

impl Vocab {
    /// The terms on show: filtered, then sorted when a heading was clicked.
    fn visible(&self, terms: &[vocabulary::Term]) -> Vec<vocabulary::Term> {
        let needle = self.filter.trim().to_lowercase();
        let mut shown: Vec<vocabulary::Term> = terms
            .iter()
            .filter(|term| {
                needle.is_empty()
                    || format!("{} {}", term.term, term.sounds_like.join(", "))
                        .to_lowercase()
                        .contains(&needle)
            })
            .cloned()
            .collect();
        if let Some((column, ascending)) = self.sort {
            shown.sort_by_key(|term| {
                if column == 0 {
                    term.term.to_lowercase()
                } else {
                    term.sounds_like.join(", ").to_lowercase()
                }
            });
            if !ascending {
                shown.reverse();
            }
        }
        shown
    }

    fn duplicates(terms: &[vocabulary::Term]) -> Vec<String> {
        let mut seen = Vec::new();
        let mut duplicates = Vec::new();
        for term in terms {
            let key = snippets::normalize(&term.term);
            if seen.contains(&key) {
                if !duplicates.contains(&term.term) {
                    duplicates.push(term.term.clone());
                }
            } else {
                seen.push(key);
            }
        }
        duplicates.sort();
        duplicates
    }

    pub fn build(&self, ctx: &Ctx) -> Vec<Item> {
        let mut page = Page::new();
        page.add(view::title("Vocabulary & snippets"));
        page.add(view::caps("Vocabulary"));
        let (terms, warning) = vocabulary::load(&ctx.vocab_path());
        let broken = unreadable(&warning);
        page.maybe(
            broken,
            view::notice(
                warning.as_deref().unwrap_or(""),
                "warning",
                vec![
                    Action::link("vocab.open", "Open file"),
                    Action::link("vocab.reload", "Reload"),
                ],
            ),
        );
        page.add(view::input(
            "vocab.filter",
            "Filter terms",
            &self.filter,
            "Filter terms…",
            true,
        ));
        let shown = self.visible(&terms);
        let selected = self
            .selected
            .as_ref()
            .and_then(|name| shown.iter().position(|term| &term.term == name));
        let mut table = view::table(
            "terms",
            "Vocabulary terms",
            &[("Term", 0.4), ("Sounds like", 0.6)],
            shown
                .iter()
                .map(|term| TableRow {
                    id: term.term.clone(),
                    cells: vec![term.term.clone(), term.sounds_like.join(", ")],
                })
                .collect(),
            selected,
            6,
        );
        table.checked = true;
        table.enabled = !broken;
        page.add(table);
        page.maybe(
            terms.is_empty() && !broken && !self.adding,
            view::text(EMPTY_VOCABULARY, "hint"),
        );
        let editing = selected.map(|index| &shown[index]);
        let show_editor = !broken && (self.adding || editing.is_some());
        page.card(vec![
            (
                show_editor,
                row("term", "Term")
                    .desc(if self.adding {
                        "The word as it should be written. Press Enter to add it."
                    } else {
                        "The word as it should be written"
                    })
                    .line(
                        if self.adding {
                            ""
                        } else {
                            editing.map(|term| term.term.as_str()).unwrap_or("")
                        },
                        "Kubernetes",
                    ),
            ),
            (
                show_editor && !self.adding,
                row("aliases", "Sounds like")
                    .desc("What Cadent hears instead, separated by commas")
                    .line(
                        &editing
                            .map(|term| term.sounds_like.join(", "))
                            .unwrap_or_default(),
                        "cooper netties, kube",
                    ),
            ),
        ]);
        page.maybe(
            !terms.is_empty(),
            view::text(
                if self.sort.is_some() {
                    SORTED_NOTE
                } else {
                    ORDER_NOTE
                },
                "hint",
            ),
        );
        let duplicates = Vocab::duplicates(&terms);
        page.maybe(
            !duplicates.is_empty(),
            view::text(
                &format!(
                    "{} normalizes the same as another term — only one will win.",
                    duplicates.join(", ")
                ),
                "warning",
            ),
        );
        let undo_text = self.undo.as_ref().map(|(text, _)| text.as_str()).unwrap_or("");
        page.maybe(
            self.undo.is_some(),
            view::notice(undo_text, "", vec![Action::link("undo", "Undo")]),
        );
        let movable = !broken && self.sort.is_none() && selected.is_some() && self.filter.trim().is_empty();
        page.add(view::buttons(vec![
            Action::new("vocab.add", "Add term").enabled(!broken),
            Action::new("vocab.up", "Move up").enabled(movable),
            Action::new("vocab.down", "Move down").enabled(movable),
            Action::new("vocab.remove", "Remove")
                .kind("danger")
                .enabled(!broken && selected.is_some()),
            Action::stretch(),
        ]));
        page.add(view::buttons(vec![
            Action::text(&if broken {
                String::new()
            } else {
                counted(terms.len(), "term")
            }),
            Action::stretch(),
            Action::link("vocab.open", "Open vocabulary.json"),
        ]));

        page.gap(view::GAP);
        page.add(view::caps("Snippets"));
        let (_, snippet_warning) = snippets::load(&ctx.snippets_path());
        let snippets_broken = unreadable(&snippet_warning);
        page.maybe(
            snippets_broken,
            view::notice(
                snippet_warning.as_deref().unwrap_or(""),
                "warning",
                vec![
                    Action::link("snippets.open", "Open file"),
                    Action::link("vocab.reload", "Reload"),
                ],
            ),
        );
        let listed = if snippets_broken {
            Vec::new()
        } else {
            jsonstore::snippets_in_order(&ctx.snippets_path())
        };
        let chosen = self
            .trigger
            .as_ref()
            .and_then(|trigger| listed.iter().position(|(name, _)| name == trigger))
            .or((!listed.is_empty()).then_some(0));
        let mut triggers = view::table(
            "triggers",
            "Snippet triggers",
            &[("Say this", 0.35), ("Cadent types", 0.65)],
            listed
                .iter()
                .map(|(trigger, replacement)| TableRow {
                    id: trigger.clone(),
                    cells: vec![trigger.clone(), preview(replacement, 60)],
                })
                .collect(),
            chosen,
            4,
        );
        triggers.enabled = !snippets_broken;
        page.add(triggers);
        page.maybe(
            listed.is_empty() && !snippets_broken,
            view::text(EMPTY_SNIPPETS, "hint"),
        );
        let current = chosen.map(|index| &listed[index]);
        page.card(vec![(
            current.is_some(),
            row("trigger", "Say this")
                .desc("The phrase, said by itself, that Cadent replaces")
                .line(current.map(|(name, _)| name.as_str()).unwrap_or(""), "my address"),
        )]);
        page.maybe(
            current.is_some(),
            view::area(
                "replacement",
                "Cadent types",
                current.map(|(_, text)| text.as_str()).unwrap_or(""),
                REPLACEMENT_PLACEHOLDER,
                4,
                snippets_broken,
            ),
        );
        page.add(view::buttons(vec![
            Action::new("snippet.add", "Add snippet").enabled(!snippets_broken),
            Action::new("snippet.remove", "Remove")
                .kind("danger")
                .enabled(!snippets_broken && current.is_some()),
            Action::stretch(),
            Action::text(&if snippets_broken {
                String::new()
            } else {
                counted(listed.len(), "snippet")
            }),
            Action::link("snippets.open", "Open snippets.json"),
        ]));
        page.items
    }

    fn current_term(&self, ctx: &Ctx) -> Option<vocabulary::Term> {
        let (terms, _) = vocabulary::load(&ctx.vocab_path());
        let name = self.selected.as_ref()?;
        terms.into_iter().find(|term| &term.term == name)
    }

    fn current_trigger(&self, ctx: &Ctx) -> Option<(String, String)> {
        let listed = jsonstore::snippets_in_order(&ctx.snippets_path());
        match &self.trigger {
            Some(trigger) => listed.into_iter().find(|(name, _)| name == trigger),
            None => listed.into_iter().next(),
        }
    }

    fn remove_term(&mut self, ctx: &Ctx) {
        let Some(term) = self.current_term(ctx) else {
            return;
        };
        let (terms, _) = vocabulary::load(&ctx.vocab_path());
        let order: Vec<String> = terms.iter().map(|t| t.term.clone()).collect();
        if jsonstore::remove_term(&ctx.vocab_path(), &term.term).is_ok() {
            self.selected = None;
            self.undo = Some((
                format!("Removed “{}”.", term.term),
                Undo::Term {
                    term: term.term,
                    aliases: term.sounds_like,
                    order,
                },
            ));
        }
    }

    fn remove_snippet(&mut self, ctx: &Ctx) {
        let Some((trigger, replacement)) = self.current_trigger(ctx) else {
            return;
        };
        if jsonstore::remove_snippet(&ctx.snippets_path(), &trigger).is_ok() {
            self.trigger = None;
            self.undo = Some((
                format!("Removed “{trigger}”."),
                Undo::Snippet { trigger, replacement },
            ));
        }
    }

    /// Put back what was last removed. Ctrl+Z and the strip's own link.
    /// What is on offer to undo, in the words on the strip.
    pub fn undo_offer(&self) -> String {
        self.undo
            .as_ref()
            .map(|(text, _)| text.clone())
            .unwrap_or_default()
    }

    pub fn undo(&mut self, ctx: &Ctx) {
        match self.undo.take() {
            Some((_, Undo::Term { term, aliases, order })) => {
                let path = ctx.vocab_path();
                if jsonstore::upsert_term(&path, &term, &aliases, None).is_ok() {
                    let _ = jsonstore::reorder_terms(&path, &order);
                    self.selected = Some(term);
                }
            }
            Some((_, Undo::Snippet { trigger, replacement })) => {
                let restored =
                    jsonstore::upsert_snippet(&ctx.snippets_path(), &trigger, &replacement, None).is_ok();
                self.trigger = restored.then_some(trigger).or(self.trigger.take());
            }
            None => {}
        }
    }

    fn move_term(&mut self, ctx: &Ctx, by: i32) {
        if self.sort.is_some() || !self.filter.trim().is_empty() {
            return;
        }
        let (terms, _) = vocabulary::load(&ctx.vocab_path());
        let mut order: Vec<String> = terms.iter().map(|t| t.term.clone()).collect();
        let Some(at) = self
            .selected
            .as_ref()
            .and_then(|name| order.iter().position(|term| term == name))
        else {
            return;
        };
        let target = at as i32 + by;
        if target < 0 || target as usize >= order.len() {
            return;
        }
        order.swap(at, target as usize);
        let _ = jsonstore::reorder_terms(&ctx.vocab_path(), &order);
    }

    pub fn act(&mut self, ctx: &mut Ctx, id: &str, number: i32, text: &str) -> bool {
        let vocab_path = ctx.vocab_path();
        let snippets_path = ctx.snippets_path();
        match id {
            "vocab.filter" => self.filter = text.to_string(),
            "terms" => {
                let (terms, _) = vocabulary::load(&vocab_path);
                self.selected = self
                    .visible(&terms)
                    .get(number as usize)
                    .map(|term| term.term.clone());
                self.adding = false;
            }
            "terms.sort" => {
                let column = number as usize;
                self.sort = match self.sort {
                    Some((sorted, true)) if sorted == column => Some((column, false)),
                    Some((sorted, false)) if sorted == column => None,
                    _ => Some((column, true)),
                };
            }
            "terms.remove" | "vocab.remove" => self.remove_term(ctx),
            "terms.open" => {}
            "undo" => self.undo(ctx),
            "vocab.add" => {
                self.adding = true;
                self.selected = None;
            }
            "term" => {
                let term = text.trim();
                if term.is_empty() {
                    return true;
                }
                if self.adding {
                    if jsonstore::upsert_term(&vocab_path, term, &[], None).is_ok() {
                        self.adding = false;
                        self.selected = Some(term.to_string());
                    }
                } else if let Some(current) = self.current_term(ctx) {
                    if current.term != term
                        && jsonstore::upsert_term(
                            &vocab_path,
                            term,
                            &current.sounds_like,
                            Some(&current.term),
                        )
                        .is_ok()
                    {
                        self.selected = Some(term.to_string());
                    }
                }
            }
            "aliases" => {
                if let Some(current) = self.current_term(ctx) {
                    let aliases = aliases_of(text);
                    if aliases != current.sounds_like {
                        let _ =
                            jsonstore::upsert_term(&vocab_path, &current.term, &aliases, Some(&current.term));
                    }
                }
            }
            "vocab.up" => self.move_term(ctx, -1),
            "vocab.down" => self.move_term(ctx, 1),
            "vocab.open" => ctx.shell.open_path(&vocab_path),
            "snippets.open" => ctx.shell.open_path(&snippets_path),
            "vocab.reload" => {}
            "triggers" => {
                self.trigger = jsonstore::snippets_in_order(&snippets_path)
                    .get(number as usize)
                    .map(|(trigger, _)| trigger.clone());
            }
            "triggers.open" | "triggers.sort" => {}
            "trigger" => {
                let renamed = text.trim();
                if let Some((trigger, replacement)) = self.current_trigger(ctx) {
                    if !renamed.is_empty()
                        && renamed != trigger
                        && jsonstore::upsert_snippet(&snippets_path, renamed, &replacement, Some(&trigger))
                            .is_ok()
                    {
                        self.trigger = Some(renamed.to_string());
                    }
                }
            }
            "replacement" => {
                if let Some((trigger, replacement)) = self.current_trigger(ctx) {
                    if text != replacement {
                        let _ = jsonstore::upsert_snippet(&snippets_path, &trigger, text, None);
                    }
                }
            }
            "snippet.add" => {
                let listed = jsonstore::snippets_in_order(&snippets_path);
                let taken = |name: &str| listed.iter().any(|(trigger, _)| trigger == name);
                let mut trigger = "new trigger".to_string();
                let mut n = 1;
                while taken(&trigger) {
                    n += 1;
                    trigger = format!("new trigger {n}");
                }
                if jsonstore::upsert_snippet(&snippets_path, &trigger, "", None).is_ok() {
                    self.trigger = Some(trigger);
                }
            }
            "snippet.remove" | "triggers.remove" => self.remove_snippet(ctx),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::testing::ctx;
    use crate::view::testing::{action, find, has, words};
    use serde_json::{json, Value};

    fn write(ctx: &Ctx, vocab: Value, snippets: Value) {
        std::fs::write(ctx.vocab_path(), vocab.to_string()).unwrap();
        std::fs::write(ctx.snippets_path(), snippets.to_string()).unwrap();
    }

    fn vocab_file(ctx: &Ctx) -> Value {
        serde_json::from_str(&std::fs::read_to_string(ctx.vocab_path()).unwrap()).unwrap()
    }

    fn snippet_file(ctx: &Ctx) -> Value {
        serde_json::from_str(&std::fs::read_to_string(ctx.snippets_path()).unwrap()).unwrap()
    }

    fn terms(items: &[Item]) -> Vec<String> {
        find(items, "terms")
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect()
    }

    fn seeded(name: &str) -> (Ctx, Vocab) {
        let (ctx, _) = ctx(name);
        write(
            &ctx,
            json!({"_comment": "keep me", "terms": ["Kubernetes", {"term": "Cadent", "soundsLike": ["kay dent", "cadence"]}, "PyTorch"]}),
            json!({"_comment": "keep me too", "my address": "1 Main Street\nSpringfield", "sign off": "Thanks,\nMike"}),
        );
        (ctx, Vocab::default())
    }

    #[test]
    fn both_lists_show_what_the_files_hold_in_file_order() {
        let (ctx, pane) = seeded("vocab-load");
        let items = pane.build(&ctx);
        assert_eq!(terms(&items), vec!["Kubernetes", "Cadent", "PyTorch"]);
        assert_eq!(
            find(&items, "terms").rows[1].cells,
            vec!["Cadent", "kay dent, cadence"]
        );
        assert_eq!(
            find(&items, "triggers").rows[0].cells,
            vec!["my address", "1 Main Street Springfield"]
        );
        let said = words(&items);
        assert!(said.contains("3 terms") && said.contains("2 snippets"));
        assert!(said.contains(ORDER_NOTE));
        assert!(said.contains("Open vocabulary.json") && said.contains("Open snippets.json"));
        assert_eq!(find(&items, "replacement").value, "1 Main Street\nSpringfield");
    }

    #[test]
    fn empty_files_explain_what_each_list_is_for() {
        let (ctx, _) = ctx("vocab-empty");
        let said = words(&Vocab::default().build(&ctx));
        assert!(said.contains(EMPTY_VOCABULARY));
        assert!(said.contains(EMPTY_SNIPPETS));
        assert!(said.contains("0 terms") && said.contains("0 snippets"));
        assert!(!said.contains(ORDER_NOTE));
    }

    #[test]
    fn a_new_term_is_written_when_it_is_committed_and_never_while_blank() {
        let (mut ctx, mut pane) = seeded("vocab-add");
        let before = std::fs::read_to_string(ctx.vocab_path()).unwrap();
        pane.act(&mut ctx, "vocab.add", 0, "");
        assert!(has(&pane.build(&ctx), "term"));
        pane.act(&mut ctx, "term", 0, "   ");
        assert_eq!(std::fs::read_to_string(ctx.vocab_path()).unwrap(), before);
        pane.act(&mut ctx, "term", 0, "Anthropic");
        assert_eq!(
            vocab_file(&ctx)["terms"],
            json!(["Kubernetes", {"term": "Cadent", "soundsLike": ["kay dent", "cadence"]}, "PyTorch", "Anthropic"])
        );
        assert_eq!(vocab_file(&ctx)["_comment"], json!("keep me"));
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "terms").step, 3, "the new term is selected");
        pane.act(&mut ctx, "aliases", 0, "an tropic, anthropics ,, ");
        assert_eq!(
            vocab_file(&ctx)["terms"][3],
            json!({"term": "Anthropic", "soundsLike": ["an tropic", "anthropics"]})
        );
    }

    #[test]
    fn editing_a_term_changes_that_row_and_keeps_its_place() {
        let (mut ctx, mut pane) = seeded("vocab-edit");
        pane.act(&mut ctx, "terms", 1, "");
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "term").value, "Cadent");
        assert_eq!(find(&items, "aliases").value, "kay dent, cadence");
        pane.act(&mut ctx, "term", 0, "Cadent AI");
        assert_eq!(
            vocab_file(&ctx)["terms"],
            json!(["Kubernetes", {"term": "Cadent AI", "soundsLike": ["kay dent", "cadence"]}, "PyTorch"])
        );
        pane.act(&mut ctx, "aliases", 0, "");
        assert_eq!(vocab_file(&ctx)["terms"][1], json!("Cadent AI"));
    }

    #[test]
    fn removing_a_term_offers_an_undo_that_puts_it_back_where_it_was() {
        let (mut ctx, mut pane) = seeded("vocab-undo");
        pane.act(&mut ctx, "terms", 1, "");
        pane.act(&mut ctx, "vocab.remove", 0, "");
        assert_eq!(terms(&pane.build(&ctx)), vec!["Kubernetes", "PyTorch"]);
        let items = pane.build(&ctx);
        assert!(words(&items).contains("Removed “Cadent”."));
        assert_eq!(action(&items, "undo").label, "Undo");
        pane.act(&mut ctx, "undo", 0, "");
        assert_eq!(
            vocab_file(&ctx)["terms"],
            json!(["Kubernetes", {"term": "Cadent", "soundsLike": ["kay dent", "cadence"]}, "PyTorch"])
        );
        assert!(!words(&pane.build(&ctx)).contains("Removed"));
    }

    #[test]
    fn a_file_edited_elsewhere_is_shown_at_the_next_look_and_the_selection_follows_it() {
        let (mut ctx, mut pane) = seeded("vocab-elsewhere");
        pane.act(&mut ctx, "terms", 1, "");
        assert_eq!(find(&pane.build(&ctx), "term").value, "Cadent");
        write(
            &ctx,
            json!({"terms": ["Slint", "Kubernetes", {"term": "Cadent", "soundsLike": ["cadence"]}]}),
            json!({"new trigger": "said elsewhere"}),
        );
        let items = pane.build(&ctx);
        assert_eq!(terms(&items), vec!["Slint", "Kubernetes", "Cadent"]);
        assert_eq!(find(&items, "term").value, "Cadent");
        assert_eq!(find(&items, "aliases").value, "cadence");
        assert_eq!(find(&items, "triggers").rows[0].cells[0], "new trigger");
        pane.act(&mut ctx, "vocab.remove", 0, "");
        assert_eq!(vocab_file(&ctx)["terms"], json!(["Slint", "Kubernetes"]));
        write(&ctx, json!({"terms": ["Slint"]}), json!({}));
        assert_eq!(terms(&pane.build(&ctx)), vec!["Slint"]);
    }

    #[test]
    fn delete_in_the_table_removes_the_selected_term() {
        let (mut ctx, mut pane) = seeded("vocab-delete");
        pane.act(&mut ctx, "terms", 0, "");
        pane.act(&mut ctx, "terms.remove", 0, "");
        assert_eq!(terms(&pane.build(&ctx)), vec!["Cadent", "PyTorch"]);
    }

    #[test]
    fn moving_a_term_rewrites_the_order_on_disk() {
        let (mut ctx, mut pane) = seeded("vocab-move");
        pane.act(&mut ctx, "terms", 2, "");
        pane.act(&mut ctx, "vocab.up", 0, "");
        assert_eq!(terms(&pane.build(&ctx)), vec!["Kubernetes", "PyTorch", "Cadent"]);
        assert_eq!(find(&pane.build(&ctx), "terms").step, 1, "the selection follows");
        pane.act(&mut ctx, "vocab.up", 0, "");
        pane.act(&mut ctx, "vocab.up", 0, "");
        assert_eq!(terms(&pane.build(&ctx)), vec!["PyTorch", "Kubernetes", "Cadent"]);
        pane.act(&mut ctx, "vocab.down", 0, "");
        assert_eq!(vocab_file(&ctx)["terms"][1], json!("PyTorch"));
    }

    #[test]
    fn sorting_is_for_reading_and_leaves_the_file_alone() {
        let (mut ctx, mut pane) = seeded("vocab-sort");
        let before = std::fs::read_to_string(ctx.vocab_path()).unwrap();
        pane.act(&mut ctx, "terms", 0, "");
        pane.act(&mut ctx, "terms.sort", 0, "");
        let items = pane.build(&ctx);
        assert_eq!(terms(&items), vec!["Cadent", "Kubernetes", "PyTorch"]);
        assert!(words(&items).contains(SORTED_NOTE));
        assert!(!action(&items, "vocab.up").enabled && !action(&items, "vocab.down").enabled);
        pane.act(&mut ctx, "vocab.up", 0, "");
        pane.act(&mut ctx, "terms.sort", 0, "");
        assert_eq!(terms(&pane.build(&ctx)), vec!["PyTorch", "Kubernetes", "Cadent"]);
        pane.act(&mut ctx, "terms.sort", 0, "");
        let items = pane.build(&ctx);
        assert_eq!(terms(&items), vec!["Kubernetes", "Cadent", "PyTorch"]);
        assert!(action(&items, "vocab.up").enabled);
        assert_eq!(std::fs::read_to_string(ctx.vocab_path()).unwrap(), before);
    }

    #[test]
    fn the_filter_looks_in_terms_and_in_what_they_sound_like() {
        let (mut ctx, mut pane) = seeded("vocab-filter");
        pane.act(&mut ctx, "vocab.filter", 0, "CADENCE");
        assert_eq!(terms(&pane.build(&ctx)), vec!["Cadent"]);
        pane.act(&mut ctx, "vocab.filter", 0, "torch");
        assert_eq!(terms(&pane.build(&ctx)), vec!["PyTorch"]);
        pane.act(&mut ctx, "terms", 0, "");
        assert_eq!(find(&pane.build(&ctx), "term").value, "PyTorch");
        pane.act(&mut ctx, "vocab.filter", 0, "");
        assert_eq!(terms(&pane.build(&ctx)).len(), 3);
    }

    #[test]
    fn terms_that_collide_are_written_and_warned_about() {
        let (mut ctx, mut pane) = seeded("vocab-dup");
        pane.act(&mut ctx, "vocab.add", 0, "");
        pane.act(&mut ctx, "term", 0, "kubernetes!");
        assert_eq!(vocab_file(&ctx)["terms"][3], json!("kubernetes!"));
        assert!(words(&pane.build(&ctx))
            .contains("kubernetes! normalizes the same as another term — only one will win."));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_shown_as_an_error_and_cannot_be_edited() {
        let (mut ctx, mut pane) = seeded("vocab-broken");
        std::fs::write(ctx.vocab_path(), "{oops").unwrap();
        let items = pane.build(&ctx);
        assert!(words(&items).contains("vocabulary.json is not valid JSON"));
        assert_eq!(action(&items, "vocab.reload").label, "Reload");
        assert!(!find(&items, "terms").enabled);
        assert!(!action(&items, "vocab.add").enabled);
        assert!(!action(&items, "vocab.remove").enabled);
        pane.act(&mut ctx, "vocab.add", 0, "");
        pane.act(&mut ctx, "term", 0, "x");
        assert_eq!(std::fs::read_to_string(ctx.vocab_path()).unwrap(), "{oops");
        assert!(find(&items, "triggers").enabled, "the snippets are untouched");
    }

    #[test]
    fn open_file_shows_the_file_itself() {
        let (mut ctx, log) = ctx("vocab-open");
        let mut pane = Vocab::default();
        pane.act(&mut ctx, "vocab.open", 0, "");
        pane.act(&mut ctx, "snippets.open", 0, "");
        assert_eq!(log.borrow().opened, vec![ctx.vocab_path(), ctx.snippets_path()]);
    }

    #[test]
    fn a_snippet_is_added_named_edited_and_removed_with_an_undo() {
        let (mut ctx, mut pane) = seeded("vocab-snippets");
        pane.act(&mut ctx, "snippet.add", 0, "");
        pane.act(&mut ctx, "snippet.add", 0, "");
        assert_eq!(snippet_file(&ctx)["new trigger"], json!(""));
        assert_eq!(snippet_file(&ctx)["new trigger 2"], json!(""));
        let items = pane.build(&ctx);
        assert_eq!(find(&items, "trigger").value, "new trigger 2");
        assert!(words(&items).contains("4 snippets"));
        pane.act(&mut ctx, "trigger", 0, "home wifi");
        pane.act(&mut ctx, "replacement", 0, "correct horse\nbattery staple");
        assert_eq!(
            snippet_file(&ctx)["home wifi"],
            json!("correct horse\nbattery staple")
        );
        assert_eq!(snippet_file(&ctx).get("new trigger 2"), None);
        assert_eq!(snippet_file(&ctx)["_comment"], json!("keep me too"));
        pane.act(&mut ctx, "triggers", 0, "");
        assert_eq!(find(&pane.build(&ctx), "trigger").value, "my address");
        pane.act(&mut ctx, "snippet.remove", 0, "");
        assert_eq!(snippet_file(&ctx).get("my address"), None);
        assert!(words(&pane.build(&ctx)).contains("Removed “my address”."));
        pane.act(&mut ctx, "undo", 0, "");
        assert_eq!(
            snippet_file(&ctx)["my address"],
            json!("1 Main Street\nSpringfield")
        );
    }

    #[test]
    fn the_page_keeps_its_shape_whatever_is_selected_or_hidden() {
        let (mut ctx, mut pane) = seeded("vocab-shape");
        let base = pane.build(&ctx).len();
        pane.act(&mut ctx, "terms", 0, "");
        assert_eq!(pane.build(&ctx).len(), base);
        pane.act(&mut ctx, "vocab.remove", 0, "");
        assert_eq!(pane.build(&ctx).len(), base);
        pane.act(&mut ctx, "vocab.add", 0, "");
        assert_eq!(pane.build(&ctx).len(), base);
        std::fs::write(ctx.vocab_path(), "{oops").unwrap();
        assert_eq!(pane.build(&ctx).len(), base);
    }
}
