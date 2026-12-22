//! Screens of the registry in `screens.rs` about editing names in place.

use crate::{
    model::Msg,
    screens::{Screen, photos, select, with_selection},
};

pub mod id {
    pub const RENAME_GRID: &str = "rename-grid";
    pub const RENAME_LAST_ROW: &str = "rename-last-row";
}

pub const EDIT_SCREENS: &[Screen] = &[
    Screen {
        id: id::RENAME_GRID,
        about: "F2 on a picture in the grid: the rename popover under its cell",
        build: |h, home| {
            photos(h, home);
            let first = h
                .app()
                .tab()
                .entries()
                .next()
                .map_or_else(String::new, |e| e.name().to_owned());
            select(h, &[first.as_str()]);
            h.send(Msg::StartRename);
        },
    },
    Screen {
        id: id::RENAME_LAST_ROW,
        about: "F2 on the last row of a long folder: the list scrolls to it and the popover opens above the row",
        build: |h, home| {
            with_selection(h, home, &["todo.md"]);
            h.send(Msg::StartRename);
        },
    },
];
