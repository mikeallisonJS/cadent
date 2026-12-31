//! Between the plain view model and the toolkit's: items turned into the
//! markup's structs and updated in place, and a look turned into colours.

use crate::theme::Look;
use crate::view;
use crate::{Action, Choice, Item, TableRow, Theme};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

fn shared(text: &str) -> SharedString {
    SharedString::from(text)
}

/// Today's copy calls the machine "this PC" on every OS. On a Mac the
/// window says "this Mac". Only Cadent's own words pass through here, never
/// a value the user typed.
fn worded(text: &str) -> SharedString {
    if cfg!(target_os = "macos") && text.contains("this PC") {
        SharedString::from(text.replace("this PC", "this Mac"))
    } else {
        SharedString::from(text)
    }
}

fn list<T: Clone + 'static>(values: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(values))
}

pub fn item(from: &view::Item) -> Item {
    Item {
        kind: shared(&from.kind),
        id: shared(&from.id),
        title: worded(&from.title),
        desc: worded(&from.desc),
        hint: worded(&from.hint),
        control: shared(&from.control),
        tone: shared(&from.tone),
        value: shared(&from.value),
        placeholder: shared(&from.placeholder),
        checked: from.checked,
        enabled: from.enabled,
        first: from.first,
        last: from.last,
        number: from.number,
        minimum: from.minimum,
        maximum: from.maximum,
        step: from.step,
        suffix: shared(&from.suffix),
        special: shared(&from.special),
        choices: list(
            from.choices
                .iter()
                .map(|choice| Choice {
                    value: shared(&choice.value),
                    title: shared(&choice.title),
                    subtitle: worded(&choice.subtitle),
                    chip: worded(&choice.chip),
                    warn: choice.warn,
                    enabled: choice.enabled,
                    spoken: worded(&choice.spoken()),
                })
                .collect(),
        ),
        columns: list(from.columns.iter().map(|name| shared(name)).collect()),
        weights: list(from.weights.clone()),
        rows: list(
            from.rows
                .iter()
                .map(|row| TableRow {
                    id: shared(&row.id),
                    cells: list(row.cells.iter().map(|cell| shared(cell)).collect()),
                    spoken: shared(&row.spoken()),
                })
                .collect(),
        ),
        actions: list(
            from.actions
                .iter()
                .map(|action| Action {
                    id: shared(&action.id),
                    label: shared(&action.label),
                    kind: shared(&action.kind),
                    enabled: action.enabled,
                })
                .collect(),
        ),
        x: from.x,
        y: from.y,
    }
}

/// A list of items on screen. Setting it again changes only the items that
/// differ, where they are, so a control that has the keyboard keeps it.
pub struct Items {
    model: Rc<VecModel<Item>>,
    shown: RefCell<Vec<view::Item>>,
}

impl Default for Items {
    fn default() -> Self {
        Items {
            model: Rc::new(VecModel::default()),
            shown: RefCell::new(Vec::new()),
        }
    }
}

impl Items {
    pub fn model(&self) -> ModelRc<Item> {
        ModelRc::from(self.model.clone())
    }

    pub fn set(&self, items: Vec<view::Item>) {
        let mut shown = self.shown.borrow_mut();
        for (index, wanted) in items.iter().enumerate() {
            if index >= self.model.row_count() {
                self.model.push(item(wanted));
            } else if shown.get(index) != Some(wanted) {
                self.model.set_row_data(index, item(wanted));
            }
        }
        while self.model.row_count() > items.len() {
            self.model.remove(self.model.row_count() - 1);
        }
        *shown = items;
    }
}

fn color(rgb: u32) -> Color {
    Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Dress a window. Every colour is written, so nothing of an earlier look
/// is left behind when the system changes its mind.
pub fn wear<W: ComponentHandle>(window: &W, look: &Look)
where
    for<'a> Theme<'a>: slint::Global<'a, W>,
{
    let theme = window.global::<Theme>();
    let palette = &look.palette;
    theme.set_bg(color(palette.bg));
    theme.set_sidebar(color(palette.sidebar));
    theme.set_surface(color(palette.surface));
    theme.set_border(color(palette.border));
    theme.set_text(color(palette.text));
    theme.set_dim(color(palette.dim));
    theme.set_faint(color(palette.faint));
    theme.set_accent(color(palette.accent));
    theme.set_on_accent(color(palette.on_accent));
    theme.set_accent_text(color(palette.accent_text));
    theme.set_accent_soft(color(palette.accent_soft));
    theme.set_selected(color(palette.selected));
    theme.set_hover(color(palette.hover));
    theme.set_input(color(palette.input));
    theme.set_warning(color(palette.warning));
    theme.set_warning_soft(color(palette.warning_soft));
    theme.set_danger(color(palette.danger));
    theme.set_focus(color(palette.focus));
    theme.set_contrast(look.contrast);
    theme.set_dark(crate::theme::is_dark(palette));
    theme.set_scale(look.scale);
    theme.set_animate(look.animate);
    theme.set_chosen_row_is_an_element(cfg!(target_os = "linux"));
}
