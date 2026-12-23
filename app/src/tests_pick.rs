use std::fs;

use zelazo::{
    app::{Key, Modifiers},
    test::Find,
};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap()
}

fn select(h: &mut H, name: &str) {
    let row = row_of(h, name);
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
}

fn pick_listed(h: &mut H) {
    wait_for(h, "folders listed", |app| {
        app.folder_pick.as_ref().is_some_and(|p| !p.loading)
    });
}

fn no_diagnostics(h: &mut H) {
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn copy_to_from_the_item_menu_copies_into_the_folder_entered_in_the_dialog() {
    let dir = fixture("copy-to");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    let mut h = harness(&dir);
    select(&mut h, "a.txt");
    let row = row_of(&h, "a.txt");
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    h.click(Find::text("Copy or move")).unwrap();
    h.settle();
    h.click(Find::text("Copy to...")).unwrap();
    pick_listed(&mut h);
    assert_eq!(h.app().folder_pick.as_ref().unwrap().dir, dir);
    no_diagnostics(&mut h);
    h.double_click("pick-row-0").unwrap();
    pick_listed(&mut h);
    assert_eq!(h.app().folder_pick.as_ref().unwrap().dir, dir.join("sub"));
    assert_eq!(h.app().folder_pick.as_ref().unwrap().folders, ["deeper"]);
    h.click("pick-ok").unwrap();
    wait_for(&mut h, "copy finished", |app| app.transfers.is_empty());
    assert!(h.app().folder_pick.is_none());
    assert_eq!(fs::read(dir.join("sub/a.txt")).unwrap(), b"hello");
    assert!(dir.join("a.txt").exists(), "a copy leaves the original");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn move_to_with_the_keyboard_moves_into_the_chosen_folder_and_remembers_it() {
    let dir = fixture("move-to");
    fs::create_dir_all(dir.join("other")).unwrap();
    let mut h = harness(&dir);
    select(&mut h, "a.txt");
    h.send(Msg::Pick(crate::folder_pick::PickMsg::Start(
        mykrut_core::copy_progress::Op::Move,
    )));
    pick_listed(&mut h);
    assert_eq!(h.app().folder_pick.as_ref().unwrap().folders, ["other", "sub"]);
    assert!(
        h.app().folder_pick.as_ref().unwrap().blocked().is_some(),
        "a move needs another folder"
    );
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().folder_pick.as_ref().unwrap().destination(), dir.join("sub"));
    no_diagnostics(&mut h);
    h.press_key(Key::Enter, Modifiers::CTRL).unwrap();
    wait_for(&mut h, "move finished", |app| app.transfers.is_empty());
    assert!(dir.join("sub/a.txt").exists());
    assert!(!dir.join("a.txt").exists());
    assert_eq!(h.app().pick_last_dir.as_deref(), Some(dir.join("sub").as_path()));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_dialog_goes_up_with_backspace_and_closes_with_escape_without_copying() {
    let dir = fixture("pick-cancel");
    let mut h = harness(&dir);
    select(&mut h, "sub");
    h.send(Msg::Pick(crate::folder_pick::PickMsg::Start(
        mykrut_core::copy_progress::Op::Copy,
    )));
    pick_listed(&mut h);
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert!(
        h.app().folder_pick.as_ref().unwrap().blocked().is_some(),
        "not into itself"
    );
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    pick_listed(&mut h);
    assert_eq!(
        h.app().folder_pick.as_ref().unwrap().dir.as_path(),
        dir.parent().unwrap()
    );
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().folder_pick.is_none());
    assert!(h.app().transfers.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_folder_made_in_the_dialog_is_chosen_and_takes_the_copy() {
    let dir = fixture("copy-to-new");
    let mut h = harness(&dir);
    select(&mut h, "a.txt");
    h.send(Msg::Pick(crate::folder_pick::PickMsg::Start(
        mykrut_core::copy_progress::Op::Copy,
    )));
    pick_listed(&mut h);
    h.click("pick-new").unwrap();
    h.settle();
    h.type_text(crate::folder_pick_view::NEW_NAME_KEY, "sub").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the name is refused", |app| {
        app.folder_pick.as_ref().is_some_and(|p| p.new_error.is_some())
    });
    no_diagnostics(&mut h);
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    let pick = h.app().folder_pick.as_ref().expect("Escape closes only the name field");
    assert!(pick.new_name.is_none());

    h.click("pick-new").unwrap();
    h.settle();
    h.type_text(crate::folder_pick_view::NEW_NAME_KEY, "fresh").unwrap();
    h.click("pick-new-create").unwrap();
    wait_for(&mut h, "the new folder listed and chosen", |app| {
        app.folder_pick
            .as_ref()
            .is_some_and(|p| !p.loading && p.new_name.is_none() && p.destination() == dir.join("fresh"))
    });
    no_diagnostics(&mut h);
    h.click("pick-ok").unwrap();
    wait_for(&mut h, "copy finished", |app| app.transfers.is_empty());
    assert_eq!(fs::read(dir.join("fresh/a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn extract_to_puts_what_the_archive_holds_inside_the_chosen_folder() {
    let dir = fixture("extract-to");
    crate::archive::compress(&dir, "pack.tar.gz", &[dir.join("a.txt")], None).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::Refresh);
    wait_for(&mut h, "archive listed", |app| {
        app.tab().entries().any(|e| e.name() == "pack.tar.gz")
    });
    select(&mut h, "pack.tar.gz");
    let row = row_of(&h, "pack.tar.gz");
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    h.click(Find::text("Extract to...")).unwrap();
    pick_listed(&mut h);
    no_diagnostics(&mut h);
    h.rect(Find::text("Extract 1 archive to")).unwrap();
    let sub = h
        .app()
        .folder_pick
        .as_ref()
        .unwrap()
        .folders
        .iter()
        .position(|f| f == "sub")
        .unwrap();
    h.click(format!("pick-row-{sub}").as_str()).unwrap();
    h.settle();
    h.click("pick-ok").unwrap();
    wait_for(&mut h, "extracted", |_| dir.join("sub/a.txt").exists());
    assert!(h.app().folder_pick.is_none());
    assert_eq!(
        fs::read(dir.join("sub/a.txt")).unwrap(),
        b"hello",
        "its single file, without a folder around it"
    );
    assert!(!dir.join("sub/pack").exists() && !dir.join("pack").exists());
    fs::remove_dir_all(&dir).unwrap();
}
