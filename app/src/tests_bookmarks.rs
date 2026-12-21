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
