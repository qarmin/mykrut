//! Screens of the registry in `screens.rs` about the files in place: names edited under their row, a menu opened from the keyboard, expanded folders, thumbnails in the list, a picture's menu, grid captions and their setting, drags (also out of the window), a folder's properties, location suggestions.

use zelazo::{app::Modifiers, test::Selector};

use crate::{
    model::Msg,
    screens::{Screen, photos, select, with_selection},
};

pub mod id {
    pub const RENAME_GRID: &str = "rename-grid";
    pub const RENAME_LAST_ROW: &str = "rename-last-row";
    pub const FIELD_MENU: &str = "field-menu";
    pub const LIST_EXPANDED: &str = "list-expanded";
    pub const GRID_CAPTIONS: &str = "grid-captions";
    pub const GRID_CAPTION_MENU: &str = "grid-caption-menu";
    pub const GRID_LONG_NAMES: &str = "grid-long-names";
    pub const DELETING: &str = "deleting";
    pub const TYPE_AHEAD: &str = "type-ahead";
    pub const CHOOSER: &str = "chooser";
    pub const CHOOSER_SAVE: &str = "chooser-save";
    pub const DRAG_COPY: &str = "drag-copy";
    pub const DROP_ASK: &str = "drop-ask";
    pub const DRAG_OUT: &str = "drag-out";
    pub const PROPERTIES_FOLDER: &str = "properties-folder";
    pub const PATH_SUGGEST: &str = "path-suggest";
    pub const KEY_MENU: &str = "key-menu";
    pub const LIST_THUMBNAILS: &str = "list-thumbnails";
    pub const PICTURE_MENU: &str = "picture-menu";
    pub const CUT_GRID: &str = "cut-grid";
    pub const CUT_LIST: &str = "cut-list";
    pub const MENU_LIGHT: &str = "menu-light";
}

const CUT_PICTURES: [&str; 3] = ["img_001.png", "img_002.png", "img_007.png"];

pub const EDIT_SCREENS: &[Screen] = &[
    Screen {
        id: id::CUT_GRID,
        about: "three pictures cut in the grid: pale, with scissors in the corner, until they are pasted",
        build: |h, home| {
            photos(h, home);
            select(h, &CUT_PICTURES);
            h.send(Msg::Cut);
            select(h, &["img_009.png"]);
        },
    },
    Screen {
        id: id::CUT_LIST,
        about: "two files cut in the list view: pale names and icons",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "paper.pdf"]);
            h.send(Msg::Cut);
            select(h, &["report.csv"]);
        },
    },
    Screen {
        id: id::MENU_LIGHT,
        about: "the menu of a file in the light theme",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::SetThemeMode(crate::theme_mode::ThemeMode::Light));
            h.send(Msg::OpenMenu(320.0, 180.0, Some(0)));
        },
    },
    Screen {
        id: id::PICTURE_MENU,
        about: "the item menu of a picture with Set as wallpaper under Open with, like Nautilus and Nemo",
        build: |h, home| {
            crate::screens::go(h, &home.join("Pictures/set"));
            h.send(Msg::OpenMenu(320.0, 140.0, Some(1)));
        },
    },
    Screen {
        id: id::LIST_THUMBNAILS,
        about: "a folder of pictures in the list view: each row shows its thumbnail in place of the icon, like Nautilus and Nemo",
        build: |h, home| {
            crate::screens::go(h, &home.join("Pictures/set"));
            select(h, &["img_002.png"]);
            h.send(Msg::ThumbTick);
            h.wait_until(crate::screens::WAIT, |a| {
                a.thumbs.in_flight() == 0 && a.thumbs.used_bytes() > 0
            });
        },
    },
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
    Screen {
        id: id::FIELD_MENU,
        about: "the menu of a text field under the right button, over the rename popover",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::StartRename);
            h.settle();
            let _ = h.context_click(crate::dialogs::NAME_FIELD);
        },
    },
    Screen {
        id: id::LIST_EXPANDED,
        about: "expandable folders on: projects expanded in place, its files indented under it, one selected",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::SetExpandable(true));
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "projects") else {
                return;
            };
            h.send(Msg::ToggleExpand { tab: 0, row });
            h.wait_until(crate::screens::WAIT, |app| {
                app.tab().expanded.len() == 1 && app.tab().len() > 20
            });
            let inner = h.app().tab().entries().nth(row + 1).map(|e| e.name().to_owned());
            if let Some(inner) = inner {
                select(h, &[inner.as_str()]);
            }
        },
    },
    Screen {
        id: id::KEY_MENU,
        about: "Shift+F10 on a picture selected in the grid: its menu opens at its cell with the first entry focused",
        build: |h, home| {
            photos(h, home);
            let first = h.app().tab().entry(0).map(|e| e.name().to_owned());
            if let Some(first) = first {
                select(h, &[first.as_str()]);
            }
            let _ = h.press_key(zelazo::app::Key::F(10), Modifiers::SHIFT);
        },
    },
    Screen {
        id: id::GRID_CAPTIONS,
        about: "the home folder in the grid with the Size caption: item counts under folders, sizes under files",
        build: |h, home| {
            with_selection(h, home, &["projects"]);
            h.send(Msg::SetGridCaption(crate::grid_caption::GridCaption::Size));
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
            h.wait_until(crate::screens::WAIT, |app| app.counts_pending() == 0);
        },
    },
    Screen {
        id: id::GRID_CAPTION_MENU,
        about: "the views page of the settings with the list of grid captions open, Permissions chosen",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::SetGridCaption(crate::grid_caption::GridCaption::Permissions));
            h.send(Msg::OpenSettings);
            h.send(Msg::SettingsPage(crate::settings_ui::SettingsPage::Views));
            h.send(Msg::GridCaptionMenu(zelazo::widgets::DropdownInput::Toggle));
        },
    },
    Screen {
        id: id::GRID_LONG_NAMES,
        about: "the end of Documents in the grid: long names break into two lines under the icon and end in an ellipsis",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
            h.settle();
            let _ = h.press_key(zelazo::app::Key::End, zelazo::app::Modifiers::NONE);
        },
    },
    Screen {
        id: id::DELETING,
        about: "a permanent delete running: the status bar counts the removed entries and offers Cancel",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::Preview(crate::screens_preview::Preview::Deleting(12_345)));
        },
    },
    Screen {
        id: id::CHOOSER,
        about: "started with --choose file: a bar above the status bar names the picked file and offers Cancel and Open",
        build: |h, home| {
            h.send(Msg::Preview(crate::screens_preview::Preview::Chooser(
                crate::chooser::ChooseMode::File,
            )));
            with_selection(h, home, &["notes.txt"]);
        },
    },
    Screen {
        id: id::CHOOSER_SAVE,
        about: "started with --choose save: notes.txt typed over a file already there, Save pressed once warns",
        build: |h, home| {
            h.send(Msg::Preview(crate::screens_preview::Preview::Chooser(
                crate::chooser::ChooseMode::Save,
            )));
            with_selection(h, home, &[]);
            h.send(Msg::ChooserName("notes.txt".to_owned()));
            h.send(Msg::ChooserAccept);
        },
    },
    Screen {
        id: id::TYPE_AHEAD,
        about: "\"rep\" typed over the files: report.csv is selected and the typed name shows in a chip at the bottom right",
        build: |h, home| {
            with_selection(h, home, &[]);
            for c in ['r', 'e', 'p'] {
                let _ = h.press_key(zelazo::app::Key::Char(c), zelazo::app::Modifiers::NONE);
            }
        },
    },
    Screen {
        id: id::DRAG_COPY,
        about: "notes.txt dragged onto the projects folder with Ctrl held: the folder is the target, the status line says it copies",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let tab = h.app().tab();
            let row = |name: &str| tab.entries().position(|e| e.name() == name);
            let (Some(file), Some(folder)) = (row("notes.txt"), row("projects")) else {
                return;
            };
            let (Ok(from), Ok(to)) = (
                h.rect(format!("t0-row-{file}").as_str()),
                h.rect(format!("t0-row-{folder}").as_str()),
            ) else {
                return;
            };
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            h.set_modifiers(Modifiers::CTRL);
            let _ = h.drag_to(to.x + 40.0, to.y + 5.0);
        },
    },
    Screen {
        id: id::DROP_ASK,
        about: "notes.txt dropped on the projects folder with Alt held: a menu at the pointer asks Copy here, Move here, Link here or Cancel",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let tab = h.app().tab();
            let row = |name: &str| tab.entries().position(|e| e.name() == name);
            let (Some(file), Some(folder)) = (row("notes.txt"), row("projects")) else {
                return;
            };
            let (Ok(from), Ok(to)) = (
                h.rect(format!("t0-row-{file}").as_str()),
                h.rect(format!("t0-row-{folder}").as_str()),
            ) else {
                return;
            };
            let onto = Selector::Point(to.x + 40.0, to.y + 5.0);
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            h.set_modifiers(Modifiers::ALT);
            let _ = h.drag_to(to.x + 40.0, to.y + 5.0);
            let _ = h.release(onto);
            h.set_modifiers(Modifiers::default());
        },
    },
    Screen {
        id: id::DRAG_OUT,
        about: "notes.txt dragged past the left edge of the window: the platform drag to other applications took over, the status line says so",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(file) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            let Ok(from) = h.rect(format!("t0-row-{file}").as_str()) else {
                return;
            };
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(from.x + 20.0, from.y + 5.0);
            let _ = h.drag_to(-30.0, from.y + 5.0);
        },
    },
    Screen {
        id: id::PROPERTIES_FOLDER,
        about: "the General tab of a folder: its icon, name and kind on top, the counted total and the free space",
        build: |h, home| {
            with_selection(h, home, &["projects"]);
            h.send(Msg::ShowProperties);
            h.wait_until(crate::screens::WAIT, |a| {
                a.properties.as_ref().is_some_and(|p| !p.counting)
            });
        },
    },
    Screen {
        id: id::PATH_SUGGEST,
        about: "Ctrl+L and a typed path: the home folder's subfolders under the location field, the second one chosen",
        build: |h, home| {
            with_selection(h, home, &[]);
            let _ = h.press_key(zelazo::app::Key::Char('l'), Modifiers::CTRL);
            let text = home.join("D").display().to_string();
            let _ = h.type_text(crate::path_bar::PATH_FIELD, &text);
            h.wait_until(crate::screens::WAIT, |a| a.tab().suggest.text == text);
            h.send(Msg::PathSuggestStep(true));
            h.send(Msg::PathSuggestStep(true));
        },
    },
];
