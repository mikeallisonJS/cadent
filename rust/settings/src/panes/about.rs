//! About: what this is, and what it is built with.
//!
//! The toolkit's royalty-free licence asks that its own "About Slint" widget
//! be shown on an About screen that the app's top-level menu leads to. This
//! is that screen: the tray's "About Cadent…" and the sidebar both open it.

use crate::view::{self, Action, Item, Page};

pub const BUILT_WITH: &str =
    "Cadent's windows are drawn with Slint. Everything else Cadent is built with is listed, with its licence, in the licences folder beside the program.";
pub const LOCAL: &str = "Dictation that runs on this PC. Nothing you say is uploaded.";

pub fn build() -> Vec<Item> {
    let mut page = Page::new();
    page.add(view::title("About"));
    page.add(view::text(
        &format!("Cadent {}", env!("CARGO_PKG_VERSION")),
        "plain",
    ));
    page.add(view::text(LOCAL, ""));
    page.gap(view::GAP);
    page.add(view::caps("Built with"));
    page.add(Item {
        kind: "about-slint".into(),
        id: "about-slint".into(),
        enabled: true,
        ..Item::default()
    });
    page.add(view::text(BUILT_WITH, "hint"));
    page.add(view::buttons(vec![
        Action::link("licences.open", "Open the licences folder"),
        Action::stretch(),
    ]));
    page.items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::testing::{has, words};

    #[test]
    fn the_about_page_carries_the_toolkits_attribution_widget() {
        let items = build();
        assert!(has(&items, "about-slint"));
        assert_eq!(items.iter().filter(|item| item.kind == "about-slint").count(), 1);
        let said = words(&items);
        assert!(said.contains("About"));
        assert!(said.contains("drawn with Slint"));
        assert!(said.contains("Open the licences folder"));
    }
}
