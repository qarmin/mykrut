//! Screens of the registry in `screens.rs` about the folder tree in the sidebar.

use zelazo::{
    test::{Harness, Selector},
    widgets::TreeInput,
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    screens::{Preview, Screen, WAIT, id, with_selection},
    side_tree::TreeMsg,
};

const TREE_MENU_AT: (f32, f32) = (60.0, 160.0);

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

pub const TREE_SCREENS: &[Screen] = &[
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
];
