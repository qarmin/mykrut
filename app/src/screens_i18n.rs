//! Screens of the registry in `screens.rs` drawn in another language than English.

use mykrut_core::Op;

use crate::{
    folder_pick::PickMsg,
    i18n::Language,
    model::Msg,
    screens::{Preview, Screen, WAIT, with_selection},
};

pub mod id {
    pub const POLISH_MENU: &str = "polish-menu";
    pub const POLISH_MENU_BAR: &str = "polish-menu-bar";
    pub const POLISH_SETTINGS: &str = "polish-settings";
    pub const POLISH_PROPERTIES: &str = "polish-properties";
    pub const POLISH_COPY_TO: &str = "polish-copy-to";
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
    Screen {
        id: id::POLISH_PROPERTIES,
        about: "the properties of three items in Polish, with plural forms in the title and contents",
        build: |h, home| {
            h.send(Msg::Preview(Preview::Language(Language::Polish)));
            with_selection(h, home, &["a", "notes.txt", "todo.md"]);
            h.send(Msg::ShowProperties);
            h.wait_until(WAIT, |a| a.properties.as_ref().is_some_and(|p| !p.counting));
        },
    },
    Screen {
        id: id::POLISH_COPY_TO,
        about: "the Copy to dialog in Polish",
        build: |h, home| {
            h.send(Msg::Preview(Preview::Language(Language::Polish)));
            with_selection(h, home, &["notes.txt", "todo.md"]);
            h.send(Msg::Pick(PickMsg::Start(Op::Copy)));
            h.send(Msg::Pick(PickMsg::Go(home.to_path_buf())));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
        },
    },
];
