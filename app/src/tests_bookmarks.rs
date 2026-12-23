use std::fs;

use zelazo::app::Key;

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness},
};

type H = zelazo::test::Harness<FileManager>;

fn bookmark(h: &mut H, path: &std::path::Path) {
    h.send(Msg::Go(path.to_path_buf()));
    h.settle();
    h.send(Msg::AddBookmark);
    h.settle();
}

fn names(h: &H) -> Vec<String> {
    h.app().bookmarks.entries.iter().map(|b| b.name.clone()).collect()
}

fn open_menu(h: &mut H, index: usize) {
    let place = h.rect(format!("place-{}", 1000 + index).as_str()).unwrap();
    h.context_click(zelazo::test::Selector::Point(
        place.x + 20.0,
        place.y + place.height / 2.0,
    ))
    .unwrap();
    h.settle();
    assert!(h.app().menu.is_some(), "a right click on a bookmark opens its menu");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn a_bookmark_is_renamed_and_moved_from_its_menu() {
    let dir = fixture("bookmark-edit");
    fs::create_dir(dir.join("other")).unwrap();
    let mut h = harness(&dir);
    bookmark(&mut h, &dir.join("sub"));
    bookmark(&mut h, &dir.join("other"));
    assert_eq!(names(&h), ["sub", "other"]);

    open_menu(&mut h, 0);
    let tree = h.tree_painted().unwrap();
    let border = |key: &str| {
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == key)
            .and_then(|n| n.paint.as_ref().and_then(|p| p.border.clone()))
    };
    assert!(
        border("place-1000").is_some(),
        "the bookmark with the open menu is outlined"
    );
    assert_ne!(border("place-1000"), border("place-1001"));
    h.click(zelazo::test::Find::text("Rename...")).unwrap();
    h.settle();
    assert_eq!(h.app().dialog_text, "sub");
    h.type_text("dialog-name", "").unwrap();
    h.press_key(Key::Char('a'), zelazo::app::Modifiers::CTRL).unwrap();
    h.type_text("dialog-name", "Work").unwrap();
    h.press_key(Key::Enter, zelazo::app::Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    assert_eq!(names(&h), ["Work", "other"]);
    assert_eq!(h.text("place-1000-label").as_deref(), Some("Work"));

    open_menu(&mut h, 0);
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    assert!(
        !actions.contains(&crate::menu::Action::MoveBookmarkUp),
        "the first bookmark cannot go up"
    );
    h.click(zelazo::test::Find::text("Move down")).unwrap();
    h.settle();
    assert_eq!(names(&h), ["other", "Work"]);
    assert_eq!(
        crate::bookmarks::load()
            .entries
            .first()
            .map(|b| b.name.clone())
            .as_deref(),
        Some("other")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_bookmark_dragged_onto_another_row_moves_there() {
    let dir = fixture("bookmark-drag");
    fs::create_dir(dir.join("other")).unwrap();
    fs::create_dir(dir.join("third")).unwrap();
    let mut h = harness(&dir);
    for name in ["sub", "other", "third"] {
        bookmark(&mut h, &dir.join(name));
    }
    let here = h.app().tab().current.clone();
    let first = h.rect("place-1000").unwrap();
    let last = h.rect("place-1002").unwrap();
    h.press_down(zelazo::test::Selector::Point(first.x + 30.0, first.y + 5.0))
        .unwrap();
    h.drag_to(first.x + 30.0, first.y + 15.0).unwrap();
    h.drag_to(last.x + 30.0, last.y + last.height / 2.0).unwrap();
    h.settle();
    assert_eq!(
        h.app().bookmark_drag,
        Some(crate::bookmark_drag::BookmarkDrag { from: 0, to: 2 })
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.release(zelazo::test::Selector::Point(last.x + 30.0, last.y + last.height / 2.0))
        .unwrap();
    h.settle();
    assert_eq!(h.app().bookmark_drag, None);
    assert_eq!(names(&h), ["other", "third", "sub"]);
    assert_eq!(h.app().tab().current, here, "a drag does not open the bookmark");
    assert_eq!(
        crate::bookmarks::load()
            .entries
            .last()
            .map(|b| b.name.clone())
            .as_deref(),
        Some("sub")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_bookmark_shows_its_folder_on_hover() {
    let dir = fixture("bookmark-tip");
    let mut h = harness(&dir);
    bookmark(&mut h, &dir.join("sub"));
    h.hover("place-1000").unwrap();
    h.advance(zelazo::widgets::TOOLTIP_DELAY_MS + 50);
    h.settle();
    let home = dirs::home_dir();
    let expected = crate::location_column::home_text(&dir.join("sub"), home.as_deref());
    assert_eq!(h.text("place-1000-tooltip-text"), Some(expected));
    h.send(crate::model::Msg::StartNewFolder);
    h.settle();
    assert_eq!(h.text("place-1000-tooltip-text"), None, "a dialog is over it");
    h.send(crate::model::Msg::DialogCancel);
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
