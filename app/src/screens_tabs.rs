//! Screens of the registry in `screens.rs` about tabs.

use crate::{
    model::Msg,
    screens::{Screen, go, with_selection},
};

pub mod id {
    pub const TABS: &str = "tabs";
    pub const TABS_GRID: &str = "tabs-grid";
    pub const TAB_MENU: &str = "tab-menu";
    pub const HISTORY_MENU: &str = "history-menu";
}

/// Where the tab menu opens: below the label of the second tab.
const TAB_MENU_AT: (f32, f32) = (200.0, 80.0);
/// Where the history menu opens: under the Back button of the window toolbar.
const HISTORY_MENU_AT: (f32, f32) = (12.0, 76.0);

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
        id: id::TABS_GRID,
        about: "the same tabs over the icon view",
        build: |h, home| {
            three_tabs(h, home);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
            h.settle();
        },
    },
    Screen {
        id: id::TAB_MENU,
        about: "right click on the second tab label: new tab, move, close other tabs, close tabs to the right, close",
        build: |h, home| {
            three_tabs(h, home);
            h.send(Msg::TabMenu(TAB_MENU_AT.0, TAB_MENU_AT.1, 1));
        },
    },
    Screen {
        id: id::HISTORY_MENU,
        about: "right click on Back after Documents, Pictures, Pictures/set and Music: the folders behind, nearest first",
        build: |h, home| {
            with_selection(h, home, &[]);
            for folder in ["Pictures", "Pictures/set", "Music"] {
                go(h, &home.join(folder));
            }
            h.send(Msg::HistoryMenu(
                HISTORY_MENU_AT.0,
                HISTORY_MENU_AT.1,
                crate::history_menu::Direction::Back,
            ));
        },
    },
];
