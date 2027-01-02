//! What a window shows, as plain data: a list of items, each a title, a card
//! row with one control, a table, a notice. The panes write these and the
//! markup draws them, so what a pane says can be tested with no window.
//!
//! A pane always writes the same number of items in the same order, with a
//! blank standing in for whatever is hidden. The window updates items in
//! place by position, so a control keeps the keyboard when something above
//! it appears or goes.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    pub value: String,
    pub title: String,
    pub subtitle: String,
    pub chip: String,
    pub warn: bool,
    pub enabled: bool,
}

impl Choice {
    pub fn plain(value: &str, title: &str) -> Choice {
        Choice {
            value: value.into(),
            title: title.into(),
            enabled: true,
            ..Choice::default()
        }
    }

    /// One string carrying everything the eye gets, chip first: it is the
    /// part that changes what the row means.
    pub fn spoken(&self) -> String {
        [&self.chip, &self.title, &self.subtitle]
            .into_iter()
            .filter(|part| !part.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableRow {
    pub id: String,
    pub cells: Vec<String>,
}

impl TableRow {
    pub fn spoken(&self) -> String {
        self.cells
            .iter()
            .filter(|cell| !cell.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Action {
    pub id: String,
    pub label: String,
    /// "", "accent", "danger", "link", "text" or "stretch".
    pub kind: String,
    pub enabled: bool,
}

impl Action {
    pub fn new(id: &str, label: &str) -> Action {
        Action {
            id: id.into(),
            label: label.into(),
            kind: String::new(),
            enabled: true,
        }
    }

    pub fn kind(mut self, kind: &str) -> Action {
        self.kind = kind.into();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Action {
        self.enabled = enabled;
        self
    }

    pub fn link(id: &str, label: &str) -> Action {
        Action::new(id, label).kind("link")
    }

    pub fn text(label: &str) -> Action {
        Action::new("", label).kind("text")
    }

    pub fn stretch() -> Action {
        Action::new("", "").kind("stretch")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub desc: String,
    pub hint: String,
    pub control: String,
    pub tone: String,
    pub value: String,
    pub placeholder: String,
    pub checked: bool,
    pub enabled: bool,
    pub first: bool,
    pub last: bool,
    pub number: i32,
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
    pub suffix: String,
    pub special: String,
    pub choices: Vec<Choice>,
    pub columns: Vec<String>,
    pub weights: Vec<f32>,
    pub rows: Vec<TableRow>,
    pub actions: Vec<Action>,
    pub x: f32,
    pub y: f32,
}

fn item(kind: &str) -> Item {
    Item {
        kind: kind.into(),
        enabled: true,
        ..Item::default()
    }
}

/// What stands in for an item that is hidden. It takes no room.
pub fn blank() -> Item {
    Item::default()
}

pub fn title(text: &str) -> Item {
    Item {
        title: text.into(),
        ..item("title")
    }
}

pub fn caps(text: &str) -> Item {
    Item {
        title: text.to_uppercase(),
        ..item("caps")
    }
}

/// A paragraph. `tone` is "" for a description, "hint", "warning" or "plain".
pub fn text(words: &str, tone: &str) -> Item {
    Item {
        title: words.into(),
        tone: tone.into(),
        ..item("text")
    }
}

pub fn space(pixels: i32) -> Item {
    Item {
        number: pixels,
        ..item("space")
    }
}

/// An inline message with actions. Never a dialog.
pub fn notice(words: &str, tone: &str, actions: Vec<Action>) -> Item {
    Item {
        title: words.into(),
        tone: tone.into(),
        actions,
        ..item("notice")
    }
}

/// A card row: a title, and nothing to use until a control is added.
pub fn row(id: &str, title: &str) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        control: "none".into(),
        ..item("row")
    }
}

impl Item {
    pub fn desc(mut self, words: &str) -> Item {
        self.desc = words.into();
        self
    }

    pub fn hint(mut self, words: &str) -> Item {
        self.hint = words.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Item {
        self.enabled = !disabled;
        self
    }

    pub fn check(mut self, on: bool) -> Item {
        self.control = "check".into();
        self.checked = on;
        self
    }

    /// A drop-down. `current` is the value that is chosen; one that is not
    /// offered shows the first choice, as today's combo boxes do.
    pub fn combo(mut self, choices: Vec<Choice>, current: &str) -> Item {
        self.control = "combo".into();
        self.number = choices
            .iter()
            .position(|choice| choice.value == current)
            .unwrap_or(0) as i32;
        self.choices = choices;
        self
    }

    /// A drop-down whose rows are two lines and a chip.
    pub fn model(self, choices: Vec<Choice>, current: &str) -> Item {
        let mut item = self.combo(choices, current);
        item.control = "model".into();
        item
    }

    pub fn button(mut self, label: &str) -> Item {
        self.control = "button".into();
        self.value = label.into();
        self
    }

    pub fn chord(mut self, label: &str) -> Item {
        self.control = "chord".into();
        self.value = label.into();
        self
    }

    pub fn spin(mut self, value: i32, minimum: i32, maximum: i32, step: i32, suffix: &str) -> Item {
        self.control = "spin".into();
        self.number = value;
        self.minimum = minimum;
        self.maximum = maximum;
        self.step = step;
        self.suffix = suffix.into();
        self
    }

    /// What a spin box calls its lowest value.
    pub fn special(mut self, words: &str) -> Item {
        self.special = words.into();
        self
    }

    pub fn line(mut self, value: &str, placeholder: &str) -> Item {
        self.control = "line".into();
        self.value = value.into();
        self.placeholder = placeholder.into();
        self
    }

    pub fn meter(mut self) -> Item {
        self.control = "meter".into();
        self
    }

    /// The value a combo row has chosen.
    #[cfg(test)]
    pub fn chosen(&self) -> &str {
        self.choices
            .get(self.number as usize)
            .map(|choice| choice.value.as_str())
            .unwrap_or("")
    }
}

/// A table of rows to pick from. `lines` is how many rows are on show.
pub fn table(
    id: &str,
    label: &str,
    columns: &[(&str, f32)],
    rows: Vec<TableRow>,
    selected: Option<usize>,
    lines: i32,
) -> Item {
    Item {
        id: id.into(),
        title: label.into(),
        columns: columns.iter().map(|(name, _)| name.to_string()).collect(),
        weights: columns.iter().map(|(_, weight)| *weight).collect(),
        rows,
        step: selected.map(|index| index as i32).unwrap_or(-1),
        number: lines,
        ..item("table")
    }
}

pub fn buttons(actions: Vec<Action>) -> Item {
    Item {
        actions,
        ..item("buttons")
    }
}

/// A box to type in. A live one reports every keystroke, as a filter wants.
pub fn input(id: &str, label: &str, value: &str, placeholder: &str, live: bool) -> Item {
    Item {
        id: id.into(),
        title: label.into(),
        value: value.into(),
        placeholder: placeholder.into(),
        checked: live,
        ..item("input")
    }
}

/// A box to type in with a list of suggestions beside it and buttons after.
pub fn pick(
    id: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    suggestions: Vec<Choice>,
    suggestions_label: &str,
    actions: Vec<Action>,
) -> Item {
    Item {
        id: id.into(),
        title: label.into(),
        value: value.into(),
        placeholder: placeholder.into(),
        choices: suggestions,
        special: suggestions_label.into(),
        actions,
        ..item("pick")
    }
}

pub fn area(id: &str, label: &str, value: &str, placeholder: &str, lines: i32, locked: bool) -> Item {
    Item {
        id: id.into(),
        title: label.into(),
        value: value.into(),
        placeholder: placeholder.into(),
        number: lines,
        checked: locked,
        ..item("area")
    }
}

pub fn progress(label: &str, percent: u64) -> Item {
    Item {
        title: label.into(),
        number: percent.min(100) as i32,
        ..item("progress")
    }
}

pub fn map(id: &str, x: f64, y: f64, snap: bool, aspect: f64) -> Item {
    Item {
        id: id.into(),
        x: x as f32,
        y: y as f32,
        checked: snap,
        number: (aspect * 100.0).round() as i32,
        ..item("map")
    }
}

/// A page being written: items with a gap between them, and cards whose
/// rows touch.
#[derive(Debug, Default)]
pub struct Page {
    pub items: Vec<Item>,
}

pub const GAP: i32 = 10;

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// Add an item, after the usual gap.
    pub fn add(&mut self, item: Item) -> &mut Page {
        self.gap(GAP);
        self.items.push(item);
        self
    }

    /// Add an item when it is wanted and a blank when it is not, so the
    /// items after it stay where they are.
    pub fn maybe(&mut self, wanted: bool, item: Item) -> &mut Page {
        if wanted {
            self.add(item)
        } else {
            self.items.push(blank());
            self.items.push(blank());
            self
        }
    }

    pub fn gap(&mut self, pixels: i32) -> &mut Page {
        self.items.push(if self.items.is_empty() {
            blank()
        } else {
            space(pixels)
        });
        self
    }

    /// Rows drawn as one card. A row that is not wanted is left out of the
    /// card and its place kept.
    pub fn card(&mut self, rows: Vec<(bool, Item)>) -> &mut Page {
        self.gap(GAP);
        let shown: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, (wanted, _))| *wanted)
            .map(|(index, _)| index)
            .collect();
        for (index, (wanted, mut row)) in rows.into_iter().enumerate() {
            if !wanted {
                self.items.push(blank());
                continue;
            }
            row.first = shown.first() == Some(&index);
            row.last = shown.last() == Some(&index);
            self.items.push(row);
        }
        self
    }
}

/// Text flattened to one line and cut to length, for a table cell.
pub fn preview(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > limit {
        format!("{}…", flat.chars().take(limit).collect::<String>())
    } else {
        flat
    }
}

/// "1 term", "3 terms".
pub fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// The item with this id, wherever it is on the page.
    pub fn find<'a>(items: &'a [Item], id: &str) -> &'a Item {
        items
            .iter()
            .find(|item| item.id == id)
            .unwrap_or_else(|| panic!("no item {id:?}"))
    }

    pub fn has(items: &[Item], id: &str) -> bool {
        items.iter().any(|item| item.id == id)
    }

    /// Every word on the page, for "does it say this anywhere".
    pub fn words(items: &[Item]) -> String {
        items
            .iter()
            .flat_map(|item| {
                [&item.title, &item.desc, &item.hint, &item.value]
                    .into_iter()
                    .cloned()
                    .chain(item.actions.iter().map(|action| action.label.clone()))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn action<'a>(items: &'a [Item], id: &str) -> &'a Action {
        items
            .iter()
            .flat_map(|item| item.actions.iter())
            .find(|action| action.id == id)
            .unwrap_or_else(|| panic!("no action {id:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_shape_when_something_is_hidden() {
        let build = |shown: bool| {
            let mut page = Page::new();
            page.add(title("T"));
            page.maybe(shown, notice("n", "", vec![]));
            page.card(vec![
                (true, row("a", "A")),
                (shown, row("b", "B")),
                (true, row("c", "C")),
            ]);
            page.items
        };
        let (with, without) = (build(true), build(false));
        assert_eq!(with.len(), without.len());
        let position = |items: &[Item], id: &str| items.iter().position(|item| item.id == id);
        assert_eq!(position(&with, "c"), position(&without, "c"));
        assert_eq!(position(&without, "b"), None);
    }

    #[test]
    fn a_card_rounds_its_first_and_last_shown_rows() {
        let mut page = Page::new();
        page.card(vec![
            (false, row("a", "A")),
            (true, row("b", "B")),
            (true, row("c", "C")),
        ]);
        let b = testing::find(&page.items, "b");
        let c = testing::find(&page.items, "c");
        assert!(b.first && !b.last);
        assert!(c.last && !c.first);
    }

    #[test]
    fn a_combo_shows_its_first_choice_for_a_value_it_does_not_offer() {
        let choices = vec![Choice::plain("a", "A"), Choice::plain("b", "B")];
        assert_eq!(row("r", "R").combo(choices.clone(), "b").number, 1);
        assert_eq!(row("r", "R").combo(choices, "zzz").number, 0);
    }

    #[test]
    fn a_model_row_is_spoken_chip_first() {
        let choice = Choice {
            title: "Best quality — Qwen3 4B".into(),
            subtitle: "Adds the most delay.  ·  2.5 GB".into(),
            chip: "Not enough memory".into(),
            ..Choice::default()
        };
        assert_eq!(
            choice.spoken(),
            "Not enough memory, Best quality — Qwen3 4B, Adds the most delay.  ·  2.5 GB"
        );
        assert_eq!(Choice::plain("x", "Light").spoken(), "Light");
    }

    #[test]
    fn previews_are_one_line_and_cut() {
        assert_eq!(preview("a\n  b\tc", 90), "a b c");
        assert_eq!(preview("abcdef", 3), "abc…");
        assert_eq!(counted(1, "term"), "1 term");
        assert_eq!(counted(0, "snippet"), "0 snippets");
    }
}
