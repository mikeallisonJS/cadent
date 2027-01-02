//! About: what this is, and what it is built with.
//!
//! The toolkit's royalty-free licence asks that its own "About Slint" widget
//! be shown on an About screen that the app's top-level menu leads to. This
//! is that screen: the tray's "About Cadent…" and the sidebar both open it.

use crate::view::{self, Action, Item, Page};

pub const BUILT_WITH: &str =
    "Cadent's windows are drawn with Slint. Everything else Cadent is built with is listed, with its licence, in the licences folder beside the program.";
pub const LOCAL: &str = "Dictation that runs on this PC. Nothing you say is uploaded.";

/// What the first start brought from today's Cadent, as its marker file
/// records it, in the words of the notice that said so. The notice can be
/// missed, or never shown where notifications are off; this is where it can
/// be read again.
pub fn came_with_you(marker: &str) -> Option<String> {
    let record: serde_json::Value = serde_json::from_str(marker).ok()?;
    let list = |key: &str| -> Vec<String> {
        record[key]
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| entry.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    if let Some(why) = record["rolled_back"].as_str() {
        return Some(format!(
            "Nothing was brought from Cadent when this app first started ({why})."
        ));
    }
    let brought = list("brought");
    if brought.is_empty() {
        return None;
    }
    let mut words = format!(
        "Brought from Cadent when this app first started: {}.",
        brought.join(", ")
    );
    for change in list("changed") {
        words.push(' ');
        words.push_str(&change);
    }
    Some(words)
}

pub fn build(marker: Option<&str>) -> Vec<Item> {
    let mut page = Page::new();
    page.add(view::title("About"));
    page.add(view::text(
        &format!("Cadent {}", env!("CARGO_PKG_VERSION")),
        "plain",
    ));
    page.add(view::text(LOCAL, ""));
    if let Some(words) = marker.and_then(came_with_you) {
        page.gap(view::GAP);
        page.add(view::caps("From Cadent"));
        page.add(view::text(&words, "hint"));
        page.add(view::buttons(vec![
            Action::link("arrival.open", "Open brought-over.json"),
            Action::stretch(),
        ]));
    }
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
    fn what_came_from_cadent_can_be_read_again_on_the_about_page() {
        let marker = r#"{"when": "1", "from": "/old", "brought": ["31 settings", "2 terms"],
            "changed": ["Start at login is off here while Cadent still starts at login."], "rolled_back": null}"#;
        let said = words(&build(Some(marker)));
        assert!(said.contains("Brought from Cadent when this app first started: 31 settings, 2 terms."));
        assert!(said.contains("Start at login is off here"));
        assert!(said.contains("Open brought-over.json"));
        let failed = r#"{"brought": [], "changed": [], "rolled_back": "the disk is full"}"#;
        assert!(words(&build(Some(failed))).contains("Nothing was brought from Cadent"));
        for nothing in [None, Some("not json"), Some(r#"{"brought": []}"#)] {
            assert!(!words(&build(nothing)).contains("From Cadent"));
        }
    }

    #[test]
    fn the_about_page_carries_the_toolkits_attribution_widget() {
        let items = build(None);
        assert!(has(&items, "about-slint"));
        assert_eq!(items.iter().filter(|item| item.kind == "about-slint").count(), 1);
        let said = words(&items);
        assert!(said.contains("About"));
        assert!(said.contains("drawn with Slint"));
        assert!(said.contains("Open the licences folder"));
    }
}
