//! Screens of the registry in `screens.rs` about tabs.

use crate::{
    model::Msg,
    screens::{Screen, with_selection},
};

pub mod id {
    pub const TABS: &str = "tabs";
    pub const TAB_MENU: &str = "tab-menu";
}

/// Where the tab menu opens: below the label of the second tab.
const TAB_MENU_AT: (f32, f32) = (200.0, 80.0);

fn three_tabs(h: &mut zelazo::test::Harness<crate::model::FileManager>, home: &std::path::Path) {
    with_selection(h, home, &[]);
    h.send(Msg::OpenInBackgroundTab(home.join("Pictures")));
    h.send(Msg::OpenInBackgroundTab(home.join("Music")));
}

pub const TABS_SCREENS: &[Screen] = &[
    Screen {
        id: id::TABS,
        about: "three tabs: Documents active, Music and Pictures opened in the background by middle clicks",
        build: three_tabs,
    },
    Screen {
        id: id::TAB_MENU,
        about: "right click on the second tab label: new tab, move, close other tabs, close tabs to the right, close",
        build: |h, home| {
            three_tabs(h, home);
            h.send(Msg::TabMenu(TAB_MENU_AT.0, TAB_MENU_AT.1, 1));
        },
    },
];
