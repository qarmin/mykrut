//! Screens of the registry in `screens.rs` about the Help menu.

use crate::{
    model::Msg,
    screens::{Screen, documents},
};

pub mod id {
    pub const HELP_MENU: &str = "help-menu";
    pub const ABOUT: &str = "about";
}

/// Index of Help in the menu bar.
const HELP: usize = 5;

pub const HELP_SCREENS: &[Screen] = &[
    Screen {
        id: id::HELP_MENU,
        about: "the Help menu of the menu bar: keyboard shortcuts (F1) and About",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::MenuBar(zelazo::widgets::MenuBarInput::Toggle(HELP)));
        },
    },
    Screen {
        id: id::ABOUT,
        about: "the About dialog: name, version, what it is, license",
        build: |h, home| {
            documents(h, home);
            h.send(Msg::ShowAbout);
        },
    },
];
