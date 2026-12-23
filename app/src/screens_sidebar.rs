//! Screens of the registry in `screens.rs` about the sidebar and the path bar.

use zelazo::test::Selector;

use crate::{
    folder_color::FolderColor,
    menu::{Action, Group},
    model::Msg,
    screens::{Screen, go, with_selection},
};

pub mod id {
    pub const DROP_NEW_BOOKMARK: &str = "drop-new-bookmark";
    pub const CRUMB_TRAIL: &str = "crumb-trail";
    pub const BOOKMARK_DRAG: &str = "bookmark-drag";
    pub const FOLDER_COLORS: &str = "folder-colors";
    pub const FOLDER_COLOR_MENU: &str = "folder-color-menu";
    pub const DROP_CRUMB: &str = "drop-crumb";
}

/// Documents, Music and Pictures of the home folder in colors of their own, and what holds them listed.
fn colored_home(h: &mut zelazo::test::Harness<crate::model::FileManager>, home: &std::path::Path) {
    for (name, color) in [
        ("Documents", FolderColor::Blue),
        ("Music", FolderColor::Purple),
        ("Pictures", FolderColor::Green),
    ] {
        crate::screens::go(h, home);
        crate::screens::select(h, &[name]);
        h.send(Msg::PaintFolders(Some(color)));
    }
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
        id: id::FOLDER_COLORS,
        about: "the grid of the home folder with Documents, Music and Pictures in colors of their own, in the sidebar too",
        build: |h, home| {
            colored_home(h, home);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
        },
    },
    Screen {
        id: id::FOLDER_COLOR_MENU,
        about: "the menu of the green Pictures folder with its Folder color submenu: a sample of each color, the current one named",
        build: |h, home| {
            colored_home(h, home);
            let row = h.app().tab().entries().position(|e| e.name() == "Pictures");
            h.send(Msg::OpenMenu(320.0, 20.0, row));
            let Some(group) = h.app().menu.as_ref().and_then(|menu| {
                menu.actions
                    .iter()
                    .position(|a| *a == Action::Group(Group::FolderColor))
            }) else {
                return;
            };
            h.send(Msg::Menu(zelazo::widgets::MenuInput::Open(vec![group])));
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
