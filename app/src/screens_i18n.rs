//! Screens of the registry in `screens.rs` drawn in another language than English.

use crate::{
    i18n::Language,
    model::Msg,
    screens::{Preview, Screen, with_selection},
};

pub mod id {
    pub const POLISH_MENU: &str = "polish-menu";
    pub const POLISH_MENU_BAR: &str = "polish-menu-bar";
    pub const POLISH_SETTINGS: &str = "polish-settings";
}

pub const LOCALIZED: &[Screen] = &[
    Screen {
        id: id::POLISH_MENU,
        about: "the context menu of a file and the sidebar in Polish",
        build: |h, home| {
            h.send(Msg::Preview(Preview::Language(Language::Polish)));
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::OpenMenu(320.0, 180.0, Some(0)));
        },
    },
    Screen {
        id: id::POLISH_MENU_BAR,
        about: "the View menu of the menu bar in Polish",
        build: |h, home| {
            h.send(Msg::Preview(Preview::Language(Language::Polish)));
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::MenuBar(zelazo::widgets::MenuBarInput::Toggle(2)));
        },
    },
    Screen {
        id: id::POLISH_SETTINGS,
        about: "the Appearance page of the settings in Polish, with the language choice",
        build: |h, home| {
            h.send(Msg::Preview(Preview::Language(Language::Polish)));
            with_selection(h, home, &[]);
            h.send(Msg::OpenSettings);
        },
    },
];
