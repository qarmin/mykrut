//! More screens of the registry in `screens.rs`: the folder chooser and drag and drop states.

use mykrut_core::Op;
use zelazo::{
    test::{Harness, Selector},
    widgets::TreeInput,
};

use crate::{
    bulk::{BulkMode, BulkMsg, TextCase},
    columns::Column,
    folder_pick::PickMsg,
    i18n::tr,
    menu::Group,
    model::{FileManager, Msg},
    props_tabs::{PropsMsg, PropsPage},
    screens::{Preview, Screen, WAIT, id, open_submenu, with_selection},
    side_tree::TreeMsg,
};

fn properties_page(h: &mut Harness<FileManager>, home: &std::path::Path, page: PropsPage) {
    with_selection(h, home, &["notes.txt"]);
    h.send(Msg::ShowProperties);
    h.send(Msg::Props(PropsMsg::Page(page)));
}

const DEVICE_MENU_AT: (f32, f32) = (60.0, 370.0);
const BOOKMARK_MENU_AT: (f32, f32) = (48.0, 545.0);

/// The folder tree over the sandbox, revealing Documents, with the Pictures folder expanded too.
fn side_tree(h: &mut Harness<FileManager>, home: &std::path::Path) {
    with_selection(h, home, &[]);
    let root = home.ancestors().nth(2).unwrap_or(home).to_path_buf();
    h.send(Msg::Preview(Preview::SidebarTree(vec![
        (tr("Home").to_owned(), home.to_path_buf()),
        (tr("File System").to_owned(), root),
    ])));
    h.wait_until(WAIT, |app| app.side_tree.pending() == 0);
    let pictures = h.app().side_tree.row_of(&home.join("Pictures"));
    if let Some(row) = pictures {
        h.send(Msg::Tree(TreeMsg::Input(TreeInput::Toggle(row))));
    }
    h.wait_until(WAIT, |app| app.side_tree.pending() == 0);
}

/// Where the tree row menu opens; fixed because a screen must not query rects before opening a menu.
const TREE_MENU_AT: (f32, f32) = (60.0, 160.0);

/// Where the list header menu opens: over the Modified header at 1100x700.
const HEADER_MENU_AT: (f32, f32) = (700.0, 112.0);

pub const MORE: &[Screen] = &[
    Screen {
        id: id::NEW_FOLDER_WITH,
        about: "the name dialog of New folder with selection, named after what three selected pictures share",
        build: |h, home| {
            crate::screens::go(h, &home.join("Pictures/set"));
            crate::screens::select(h, &["img_001.png", "img_002.png", "img_003.png"]);
            h.send(Msg::StartNewFolderWith);
        },
    },
    Screen {
        id: id::STARRED,
        about: "the starred files in place of a folder, a file and a folder starred from Documents",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "projects"]);
            h.send(Msg::Star(true));
            h.send(Msg::ShowStarred);
            h.wait_until(WAIT, |a| a.tab().search.as_ref().is_some_and(|s| !s.searching));
        },
    },
    Screen {
        id: id::GRID_STARRED,
        about: "the grid of pictures with two thumbnails starred, the star drawn over their top right corner, one of them also pinned",
        build: |h, home| {
            crate::screens::photos(h, home);
            crate::screens::select(h, &["img_001.png", "img_003.png"]);
            h.send(Msg::Star(true));
            crate::screens::select(h, &["img_003.png"]);
            h.send(Msg::Pin(true));
            crate::screens::select(h, &[]);
        },
    },
    Screen {
        id: id::PINNED,
        about: "a text file and a folder of Documents pinned to the top of the list, above the other folders",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "projects"]);
            h.send(Msg::Pin(true));
        },
    },
    Screen {
        id: id::DETAILS_PANE,
        about: "the details pane at the right with the facts of the selected text file",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::ToggleDetails);
        },
    },
    Screen {
        id: id::DETAILS_IMAGE,
        about: "the details pane showing the thumbnail of a picture selected in the list view",
        build: |h, home| {
            crate::screens::go(h, &home.join("Pictures/set"));
            crate::screens::select(h, &["img_001.png"]);
            h.send(Msg::ToggleDetails);
            h.send(Msg::ThumbTick);
            h.wait_until(WAIT, |a| {
                a.thumbs.in_flight() == 0 && a.thumbs.used_bytes() > 0 && a.details_media.has_rows()
            });
        },
    },
    Screen {
        id: id::WINDOW_FRAME,
        about: "the title bar and borders mykrut draws itself where the desktop draws none (Wayland without server decorations)",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.set_window_frame(zelazo::app::WindowFrame {
                own_decorations: true,
                maximized: false,
            });
        },
    },
    Screen {
        id: id::PROPERTIES_FOLDER_PERMISSIONS,
        about: "the Permissions tab of a folder, with the choice to apply to the enclosed items ticked",
        build: |h, home| {
            with_selection(h, home, &["projects"]);
            h.send(Msg::ShowProperties);
            h.send(Msg::Props(PropsMsg::Page(PropsPage::Permissions)));
            h.send(Msg::Props(PropsMsg::Enclosed(true)));
        },
    },
    Screen {
        id: id::PROPERTIES_MULTI_PERMISSIONS,
        about: "the Permissions tab of two files whose execute bits differ, group write ticked",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "script.sh"]);
            h.send(Msg::ShowProperties);
            h.send(Msg::Props(PropsMsg::Page(PropsPage::Permissions)));
            h.send(Msg::PropsMode(0o020, true));
        },
    },
    Screen {
        id: id::LIST_COLUMNS,
        about: "the list with the Permissions, Owner and Group columns shown and Type hidden",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::SetColumn(Column::Kind, false));
            for column in [Column::Permissions, Column::Owner, Column::Group] {
                h.send(Msg::SetColumn(column, true));
            }
        },
    },
    Screen {
        id: id::LIST_TIME_COLUMNS,
        about: "the list with the Created and Accessed columns of Nautilus and Nemo beside Modified",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::SetColumn(Column::Kind, false));
            for column in [Column::Created, Column::Accessed] {
                h.send(Msg::SetColumn(column, true));
            }
        },
    },
    Screen {
        id: id::LIST_STAR_COLUMN,
        about: "the list with the star column of Nautilus sorted by it: a starred folder and file of Documents first",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "projects"]);
            h.send(Msg::Star(true));
            h.send(Msg::SetColumn(Column::Starred, true));
            h.send(Msg::SortBy(crate::listing::SortKey::Starred));
            h.send(Msg::BackgroundDown(zelazo::app::Modifiers::NONE));
        },
    },
    Screen {
        id: id::HEADER_MENU,
        about: "right click on the list header: the shown columns are ticked",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::OpenHeaderMenu(HEADER_MENU_AT.0, HEADER_MENU_AT.1));
        },
    },
    Screen {
        id: id::EXTRACT_TO,
        about: "the folder chooser of Extract to... for an archive in Downloads",
        build: |h, home| {
            crate::screens::go(h, &home.join("Downloads"));
            crate::screens::select(h, &["sample.tar"]);
            h.send(Msg::Pick(PickMsg::StartExtract));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
        },
    },
    Screen {
        id: id::SETTINGS_SHORTCUTS,
        about: "the shortcuts page of the settings, waiting for the new keys of New window",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::OpenSettings);
            h.send(Msg::SettingsPage(crate::settings_ui::SettingsPage::Shortcuts));
            h.send(Msg::Keys(crate::shortcuts_ui::KeysMsg::Capture(
                crate::command::Command::NewWindow,
            )));
        },
    },
    Screen {
        id: id::RECENT_MENU,
        about: "the menu of a recently used file: open, open its location, remove from recent",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::ShowRecent);
            h.wait_until(WAIT, |a| a.tab().search.as_ref().is_some_and(|s| !s.searching));
            h.send(Msg::OpenMenu(TREE_MENU_AT.0 + 300.0, TREE_MENU_AT.1, Some(0)));
        },
    },
    Screen {
        id: id::SIDE_TREE,
        about: "the sidebar as a folder tree: Home expanded down to the current folder, Pictures expanded",
        build: side_tree,
    },
    Screen {
        id: id::SIDE_TREE_MENU,
        about: "the menu of a folder in the sidebar tree: open, new tab, new window, terminal, bookmark, path, properties",
        build: |h, home| {
            side_tree(h, home);
            let row = h.app().side_tree.row_of(&home.join("Pictures"));
            h.send(Msg::Tree(TreeMsg::Menu { row, at: TREE_MENU_AT }));
        },
    },
    Screen {
        id: id::SIDE_TREE_DROP,
        about: "a file dragged onto the Pictures folder of the sidebar tree, which is marked as the drop target",
        build: |h, home| {
            side_tree(h, home);
            h.settle();
            let (Some(row), Some(folder)) = (
                h.app().tab().entries().position(|e| e.name() == "notes.txt"),
                h.app().side_tree.row_of(&home.join("Pictures")),
            ) else {
                return;
            };
            let _ = h.click(format!("t0-row-{row}").as_str());
            h.settle();
            let (Ok(from), Ok(spot)) = (
                h.rect(format!("t0-row-{row}").as_str()),
                h.rect(format!("side-tree-row-{folder}").as_str()),
            ) else {
                return;
            };
            let onto = (spot.x + spot.width / 2.0, spot.y + spot.height / 2.0);
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(onto.0, onto.1);
        },
    },
    Screen {
        id: id::BULK_REPLACE,
        about: "renaming several items by find and replace with match case, one name unchanged (muted)",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md", "report.csv"]);
            h.send(Msg::StartBulkRename);
            h.send(Msg::Bulk(BulkMsg::Mode(BulkMode::Replace)));
            h.send(Msg::Bulk(BulkMsg::MatchCase(true)));
            h.send(Msg::Bulk(BulkMsg::Find("e".to_owned())));
            h.send(Msg::Bulk(BulkMsg::Replace("E".to_owned())));
        },
    },
    Screen {
        id: id::BULK_CASE,
        about: "renaming several items to uppercase, extensions kept",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md", "report.csv"]);
            h.send(Msg::StartBulkRename);
            h.send(Msg::Bulk(BulkMsg::Mode(BulkMode::Case)));
            h.send(Msg::Bulk(BulkMsg::Case(TextCase::Upper)));
        },
    },
    Screen {
        id: id::PROPERTIES_PERMISSIONS,
        about: "the permissions tab of the properties of a file",
        build: |h, home| properties_page(h, home, PropsPage::Permissions),
    },
    Screen {
        id: id::PROPERTIES_OPEN_WITH,
        about: "the open with tab of the properties of a file: the applications for its type and the default",
        build: |h, home| properties_page(h, home, PropsPage::OpenWith),
    },
    Screen {
        id: id::PROPERTIES_CHECKSUM,
        about: "the checksum tab of the properties of a file with the SHA-256 digest and a matching pasted one",
        build: |h, home| {
            properties_page(h, home, PropsPage::Checksum);
            h.wait_until(WAIT, |a| {
                a.properties.as_ref().is_some_and(|p| p.checksum.digest().is_some())
            });
            let digest = h
                .app()
                .properties
                .as_ref()
                .and_then(|p| p.checksum.digest().map(str::to_uppercase))
                .unwrap_or_default();
            h.send(Msg::Props(PropsMsg::Compare(digest)));
        },
    },
    Screen {
        id: id::COPY_TO,
        about: "the Copy to dialog browsing the home folder with one folder chosen",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md"]);
            h.send(Msg::Pick(PickMsg::Start(Op::Copy)));
            h.send(Msg::Pick(PickMsg::Go(home.to_path_buf())));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
            h.send(Msg::Pick(PickMsg::Choose(1)));
        },
    },
    Screen {
        id: id::COPY_TO_NEW,
        about: "the Copy to dialog with the name field of a new folder and a name that is taken",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::Pick(PickMsg::Start(Op::Copy)));
            h.send(Msg::Pick(PickMsg::Go(home.to_path_buf())));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
            h.send(Msg::Pick(PickMsg::NewFolder));
            h.send(Msg::Pick(PickMsg::NewName("Documents".to_owned())));
            h.send(Msg::Pick(PickMsg::CreateFolder));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| p.new_error.is_some()));
        },
    },
    Screen {
        id: id::DROP_PLACE,
        about: "a file dragged onto a bookmark in the sidebar, which is marked as the drop target",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            let (Ok(from), Ok(place)) = (h.rect(format!("t0-row-{row}").as_str()), h.rect("place-1000")) else {
                return;
            };
            let onto = (place.x + place.width / 2.0, place.y + place.height / 2.0);
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(onto.0, onto.1);
        },
    },
    Screen {
        id: id::DEVICE_MENU,
        about: "the menu of a mounted USB stick in the sidebar: open, unmount, eject, properties",
        build: |h, home| {
            with_selection(h, home, &[]);
            let devices = crate::mock::devices();
            let Some(entry) = devices
                .first()
                .map(|d| crate::side_menu::SideEntry::Device(d.device.clone()))
            else {
                return;
            };
            h.send(Msg::DevicesListed(devices));
            h.settle();
            let _ = h.scroll(crate::places::SIDEBAR_KEY, 0.0, 1000.0);
            h.send(Msg::SideMenu(DEVICE_MENU_AT.0, DEVICE_MENU_AT.1, entry));
        },
    },
    Screen {
        id: id::BOOKMARK_MENU,
        about: "the menu of the middle bookmark in the sidebar: open, rename, move up, move down, remove",
        build: |h, home| {
            with_selection(h, home, &[]);
            let Some(path) = h
                .app()
                .bookmarks
                .entries
                .get(1)
                .map(|b| std::path::PathBuf::from(&b.path))
            else {
                return;
            };
            // Beside the "Photos set" entry of the sidebar at 1100x700; asking the harness for its rectangle first
            // leaves the menu out of the rendered frame (zelazo-test, noted in PARALLEL_AGENTS.md).
            h.send(Msg::SideMenu(
                BOOKMARK_MENU_AT.0,
                BOOKMARK_MENU_AT.1,
                crate::side_menu::SideEntry::Bookmark(path),
            ));
        },
    },
    Screen {
        id: id::RENAME_BOOKMARK,
        about: "the dialog renaming a bookmark's label",
        build: |h, home| {
            with_selection(h, home, &[]);
            let Some(path) = h
                .app()
                .bookmarks
                .entries
                .first()
                .map(|b| std::path::PathBuf::from(&b.path))
            else {
                return;
            };
            h.send(Msg::SideMenu(20.0, 500.0, crate::side_menu::SideEntry::Bookmark(path)));
            h.send(Msg::MenuPick(3));
        },
    },
    Screen {
        id: id::SORT_SUBMENU,
        about: "the empty-space menu with its Sort by submenu open",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::OpenMenu(320.0, 180.0, None));
            open_submenu(h, Group::SortBy, &[]);
        },
    },
    Screen {
        id: id::OPEN_WITH_SUBMENU,
        about: "the item menu of a text file with its Open with submenu: the applications of the type, then Other application",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            h.send(Msg::OpenMenu(320.0, 120.0, Some(row)));
            open_submenu(h, Group::OpenWith, &[]);
        },
    },
    Screen {
        id: id::ARCHIVE_PROGRESS,
        about: "an archive being extracted: its entry above the status bar with the finished part and Cancel",
        build: |h, home| {
            with_selection(h, home, &[]);
            let name = "holiday photos 2025.tar.gz".to_owned();
            h.send(Msg::Preview(Preview::Archive(
                crate::archive_jobs::ArchiveWork::Extract,
                name,
                42,
            )));
        },
    },
    Screen {
        id: id::FULL_NAME,
        about: "the compact view with the whole name of the file under the pointer, which is too long for its cell",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::SetViewMode(crate::tab::ViewMode::Compact));
            h.settle();
            let entries = h.app().tab().entries();
            let Some(at) = entries.map(|e| e.name().len()).enumerate().max_by_key(|(_, len)| *len) else {
                return;
            };
            if h.hover(format!("t0-cell-{}", at.0).as_str()).is_ok() {
                h.advance(2 * zelazo::widgets::TOOLTIP_DELAY_MS);
                h.settle();
            }
        },
    },
    Screen {
        id: id::COPY_SUBMENU,
        about: "the menu of two selected files with its Copy or move submenu open",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md"]);
            let row = h.app().tab().entries().position(|e| e.name() == "notes.txt");
            h.send(Msg::OpenMenu(320.0, 120.0, row));
            open_submenu(h, Group::Copying, &[]);
        },
    },
    Screen {
        id: id::SCRIPTS_SUBMENU,
        about: "the Scripts submenu of a file with a subfolder of scripts open",
        build: |h, home| {
            let Ok(scripts) = sample_scripts(home) else {
                return;
            };
            h.send(Msg::Preview(Preview::ScriptsDir(scripts)));
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            h.send(Msg::OpenMenu(320.0, 120.0, Some(row)));
            open_submenu(h, Group::Scripts, &[0]);
        },
    },
    Screen {
        id: id::CRUMB_MENU,
        about: "the menu of a breadcrumb: the folder menu of the parent folder",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::CrumbMenu(420.0, 70.0, home.to_path_buf()));
        },
    },
    Screen {
        id: id::NO_SIDEBAR,
        about: "the window with the sidebar hidden (F9)",
        build: |h, home| {
            with_selection(h, home, &[]);
            h.send(Msg::Preview(Preview::Sidebar(false)));
        },
    },
    Screen {
        id: id::UNDO_OFFER,
        about: "the status bar offering to undo the rename that just finished",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::Preview(Preview::UndoOffer(home.join("notes.txt"))));
        },
    },
];

/// A scripts folder in the sandbox: two scripts at the top and two in an "Images" subfolder.
fn sample_scripts(home: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let dir = home.join(".local/share/mykrut/scripts");
    std::fs::create_dir_all(dir.join("Images"))?;
    for name in [
        "Count words.sh",
        "Send by mail.sh",
        "Images/Resize.sh",
        "Images/Rotate.sh",
    ] {
        let path = dir.join(name);
        std::fs::write(&path, b"#!/bin/sh\n")?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(dir)
}
