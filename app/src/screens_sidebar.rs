//! Screens of the registry in `screens.rs` about the sidebar and the path bar.

use zelazo::test::Selector;

use crate::{
    model::Msg,
    screens::{Screen, go, with_selection},
};

pub mod id {
    pub const DROP_NEW_BOOKMARK: &str = "drop-new-bookmark";
    pub const CRUMB_TRAIL: &str = "crumb-trail";
    pub const BOOKMARK_DRAG: &str = "bookmark-drag";
    pub const DROP_CRUMB: &str = "drop-crumb";
}

pub const SIDEBAR_SCREENS: &[Screen] = &[
    Screen {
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
    },
    Screen {
        id: id::BOOKMARK_DRAG,
        about: "the first bookmark dragged down onto the third one: that row gets the landing border",
        build: |h, home| {
            with_selection(h, home, &[]);
            let (Ok(first), Ok(third)) = (h.rect("place-1000"), h.rect("place-1002")) else {
                return;
            };
            let _ = h.press_down(Selector::Point(first.x + 30.0, first.y + 5.0));
            let _ = h.drag_to(first.x + 30.0, first.y + 15.0);
            let _ = h.drag_to(third.x + 30.0, third.y + third.height / 2.0);
        },
    },
    Screen {
        id: id::DROP_CRUMB,
        about: "notes.txt dragged onto the Home crumb of the path bar, which is outlined as the drop target",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            let crumb = format!("crumb-{}", home.components().count() - 1);
            let (Ok(from), Ok(to)) = (h.rect(format!("t0-row-{row}").as_str()), h.rect(crumb.as_str())) else {
                return;
            };
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(from.x + 40.0, from.y + 30.0);
            let _ = h.drag_to(to.x + to.width / 2.0, to.y + to.height / 2.0);
        },
    },
    Screen {
        id: id::CRUMB_TRAIL,
        about: "Up from Documents/projects: the path bar keeps the projects crumb greyed after the current Documents one",
        build: |h, home| {
            go(h, &home.join("Documents/projects"));
            h.send(Msg::Up);
            h.wait_until(crate::screens::WAIT, |app| !app.tab().loading);
        },
    },
];
