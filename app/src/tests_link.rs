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
    h.click(Find::text("Copy or move")).unwrap();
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
    let item = crate::command::Command::MakeLink.item(h.app());
    assert!(item.disabled);
    let row = row_of(&h, "a.txt").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    h.send(crate::command::Command::MakeLink.msg(h.app()));
    wait_for(&mut h, "link listed", |app| app.tab().len() == 3);
    fs::symlink_metadata(dir.join("Link to a.txt")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn duplicate_copies_the_selection_beside_it_and_undo_removes_the_copies() {
    let dir = fixture("duplicate");
    fs::write(dir.join("sub/inner.txt"), b"in").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.settle();
    let row = row_of(&h, "a.txt").unwrap();
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(Find::text("Copy or move")).unwrap();
    h.settle();
    h.click(Find::text("Duplicate")).unwrap();
    wait_for(&mut h, "copies listed", |app| {
        app.transfers.is_empty() && app.tab().len() == 4
    });
    assert_eq!(fs::read(dir.join("a (1).txt")).unwrap(), b"hello");
    assert_eq!(fs::read(dir.join("sub (1)/inner.txt")).unwrap(), b"in");
    let copies = [dir.join("sub (1)"), dir.join("a (1).txt")];
    assert_eq!(h.app().tab().selected_paths(), copies, "the copies are selected");
    h.send(Msg::Undo);
    wait_for(&mut h, "copies gone", |app| app.tab().len() == 2);
    assert!(!dir.join("a (1).txt").exists());
    assert!(dir.join("a.txt").exists() && dir.join("sub/inner.txt").exists());

    assert!(h.app().tab().selected.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn paste_as_link_links_to_the_copied_files_and_leaves_a_cut_one_where_it_is() {
    let dir = fixture("paste-links");
    let dest = dir.join("sub");
    let mut h = harness(&dir);
    assert!(crate::command::Command::PasteLinks.item(h.app()).disabled);
    let row = row_of(&h, "a.txt").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::Cut);
    h.settle();
    h.send(Msg::Go(dest.clone()));
    wait_for(&mut h, "the empty folder", |app| !app.tab().loading);
    h.send(Msg::OpenMenu(300.0, 300.0, None));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(Find::text("Paste as link")).unwrap();
    wait_for(&mut h, "link listed", |app| app.tab().len() == 1);
    assert_eq!(fs::read_link(dest.join("Link to a.txt")).unwrap(), dir.join("a.txt"));
    assert!(h.app().clipboard.is_cut(&dir.join("a.txt")), "the cut still waits");
    h.send(Msg::Undo);
    wait_for(&mut h, "link gone", |app| app.tab().len() == 0);
    assert!(dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn paste_as_link_prefers_files_another_program_copied_later() {
    let dir = fixture("paste-links-foreign");
    let dest = dir.join("sub");
    fs::write(dir.join("b.txt"), b"b").unwrap();
    let mut h = harness(&dest);
    h.send(Msg::PasteLinks);
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Nothing to paste"));
    h.send(Msg::PasteLinksTo(dest.clone(), vec![dir.join("b.txt")]));
    wait_for(&mut h, "link listed", |app| app.tab().len() == 1);
    assert_eq!(fs::read_link(dest.join("Link to b.txt")).unwrap(), dir.join("b.txt"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn links_are_made_for_all_the_items_or_for_none() {
    let dir = fixture("links-all");
    let long = dir.join("n".repeat(250));
    crate::make_link::make_links(&[dir.join("a.txt"), long], &dir)
        .expect_err("the name of the second link is too long");
    dir.join("Link to a.txt").symlink_metadata().unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}
