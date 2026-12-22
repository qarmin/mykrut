//! Screens of the registry in `screens.rs` about the sidebar.

use zelazo::test::Selector;

use crate::screens::{Screen, with_selection};

pub mod id {
    pub const DROP_NEW_BOOKMARK: &str = "drop-new-bookmark";
}

pub const SIDEBAR_SCREENS: &[Screen] = &[Screen {
    id: id::DROP_NEW_BOOKMARK,
    about: "a folder dragged onto the New bookmark row that the sidebar shows below the bookmarks while folders are dragged",
    build: |h, home| {
        with_selection(h, home, &["projects"]);
        let Some(row) = h.app().tab().entries().position(|e| e.name() == "projects") else {
            return;
        };
        let Ok(from) = h.rect(format!("t0-row-{row}").as_str()) else {
            return;
        };
        let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
        let _ = h.drag_to(from.x + 40.0, from.y + 80.0);
        h.settle();
        let Ok(slot) = h.rect(crate::place_drop::NEW_BOOKMARK_KEY) else {
            return;
        };
        let _ = h.drag_to(slot.x + slot.width / 2.0, slot.y + slot.height / 2.0);
    },
}];
