//! Screens of the keyboard focus (`key_focus.rs`).

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    model::{FileManager, Msg},
    screens::{Screen, go},
};

pub mod id {
    pub const FOCUS_FILES: &str = "focus-files";
    pub const FOCUS_PLACE: &str = "focus-place";
    pub const FOCUS_SEARCH_FILTER: &str = "focus-search-filter";
}

/// More than the stops of the Tab key around the window.
const MOST_STOPS: usize = 100;

fn tab_to(h: &mut Harness<FileManager>, key: &str) {
    for _ in 0..MOST_STOPS {
        let _ = h.press_key(Key::Tab, Modifiers::NONE);
        if h.tree()
            .is_ok_and(|tree| tree.nodes.iter().any(|n| n.focused && n.key.as_str() == key))
        {
            return;
        }
    }
    tracing::warn!(key, "Tab never comes to it");
}

pub const FOCUS_SCREENS: &[Screen] = &[
    Screen {
        id: id::FOCUS_FILES,
        about: "the files with the keyboard focus, brought there from a control by an arrow key",
        build: |h, home| {
            go(h, &home.join("Documents"));
            tab_to(h, "sidebar-modes-0");
            let _ = h.press_key(Key::Down, Modifiers::NONE);
        },
    },
    Screen {
        id: id::FOCUS_PLACE,
        about: "a place reached with the Tab key, Enter would open it",
        build: |h, home| {
            go(h, &home.join("Documents"));
            tab_to(h, "place-1");
        },
    },
    Screen {
        id: id::FOCUS_SEARCH_FILTER,
        about: "the open list of a search filter, moved in with the arrow keys",
        build: |h, home| {
            go(h, &home.join("Documents"));
            h.send(Msg::SearchOpen);
            tab_to(h, "t0-search-size-trigger");
            let _ = h.press_key(Key::Space, Modifiers::NONE);
        },
    },
];
