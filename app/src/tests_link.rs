use std::{fs, path::PathBuf};

use zelazo::test::Find;

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn row_of(h: &H, name: &str) -> Option<usize> {
    (0..h.app().tab().len()).find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
}

#[test]
fn make_link_from_the_item_menu_links_the_selection_and_undo_removes_the_links() {
    let dir = fixture("make-link");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.settle();
    let row = row_of(&h, "a.txt").unwrap();
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    h.click(Find::text("Make links")).unwrap();
    wait_for(&mut h, "links listed", |app| app.tab().len() == 4);
    assert_eq!(
        fs::read_link(dir.join("Link to a.txt")).unwrap(),
        PathBuf::from("a.txt")
    );
    assert_eq!(fs::read_link(dir.join("Link to sub")).unwrap(), PathBuf::from("sub"));
    assert_eq!(h.app().status_note.as_deref(), Some("Created 2 links"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::Undo);
    wait_for(&mut h, "links gone", |app| app.tab().len() == 2);
    fs::symlink_metadata(dir.join("Link to a.txt")).unwrap_err();
    assert!(dir.join("a.txt").exists(), "undo removes only the link");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_edit_menu_entry_is_disabled_without_a_selection() {
    let dir = fixture("make-link-menu");
    let mut h = harness(&dir);
    let item = crate::menu_bar_ui::Command::MakeLink.item(h.app());
    assert!(item.disabled);
    let row = row_of(&h, "a.txt").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    h.send(crate::menu_bar_ui::Command::MakeLink.msg(h.app()));
    wait_for(&mut h, "link listed", |app| app.tab().len() == 3);
    fs::symlink_metadata(dir.join("Link to a.txt")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
