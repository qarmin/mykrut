use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use zelazo_app::{Key, Modifiers};
use zelazo_test::Harness;

use crate::model::{FileManager, Msg};
use crate::tests::{fixture, harness};

fn wait_until(h: &mut Harness<FileManager>, what: &str, cond: impl Fn(&FileManager) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        h.settle();
        if cond(h.app()) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn select_by_name(h: &mut Harness<FileManager>, name: &str) {
    let row = h.app().entries.iter().position(|e| e.name() == name).expect("entry exists");
    h.send(Msg::RowDown { row, modifiers: Modifiers::NONE, clicks: 1 });
    h.settle();
}

fn dir_with_dest(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = fixture(name);
    let dest = dir.join("sub");
    (dir, dest)
}

fn go(h: &mut Harness<FileManager>, path: &Path) {
    h.send(Msg::Go(path.to_path_buf()));
    h.settle();
    wait_until(h, "listing", |app| !app.loading);
}

#[test]
fn copy_and_paste_into_another_folder() {
    let (dir, dest) = dir_with_dest("copy");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    go(&mut h, &dest);
    h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap();
    wait_until(&mut h, "copy", |app| app.transfer.is_none() && !app.loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    assert!(dir.join("a.txt").exists());
    assert!(h.app().status().contains("Copied 1"), "{}", h.app().status());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cut_and_paste_moves_the_file() {
    let (dir, dest) = dir_with_dest("cut");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_until(&mut h, "move", |app| app.transfer.is_none() && !app.loading);
    assert!(dest.join("a.txt").exists());
    assert!(!dir.join("a.txt").exists());
    assert!(h.app().clipboard.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pasting_into_the_same_folder_keeps_both() {
    let dir = fixture("same");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    h.send(Msg::Paste);
    wait_until(&mut h, "copy", |app| app.transfer.is_none() && !app.loading);
    let names: Vec<_> = h.app().entries.iter().map(|e| e.name().to_owned()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conflict_dialog_replaces_or_skips() {
    let (dir, dest) = dir_with_dest("conflict");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_until(&mut h, "conflict", |app| app.transfer.as_ref().is_some_and(|t| t.conflict.is_some()));
    h.click("conflict-skip").unwrap();
    wait_until(&mut h, "done", |app| app.transfer.is_none() && !app.loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");

    h.send(Msg::Paste);
    wait_until(&mut h, "conflict", |app| app.transfer.as_ref().is_some_and(|t| t.conflict.is_some()));
    h.click("conflict-replace").unwrap();
    wait_until(&mut h, "done", |app| app.transfer.is_none() && !app.loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancelling_a_conflict_aborts_the_batch() {
    let (dir, dest) = dir_with_dest("cancel");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_until(&mut h, "conflict", |app| app.transfer.as_ref().is_some_and(|t| t.conflict.is_some()));
    h.click("conflict-cancel").unwrap();
    wait_until(&mut h, "done", |app| app.transfer.is_none() && !app.loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn arrow_keys_move_the_selection_and_home_end_jump() {
    let dir = fixture("keys");
    for i in 0..40 {
        fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
    }
    let mut h = harness(&dir);
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().cursor, Some(0));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().cursor, Some(1));
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().selected.len(), 2);
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let last = h.app().entries.len() - 1;
    assert_eq!(h.app().cursor, Some(last));
    assert_eq!(h.app().selected.len(), 1);
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    assert_eq!(h.app().cursor, Some(0));
    h.press_key(Key::PageDown, Modifiers::NONE).unwrap();
    assert!(h.app().cursor.unwrap() > 3);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn type_ahead_jumps_to_a_matching_name() {
    let dir = fixture("ahead");
    fs::write(dir.join("zebra.txt"), b"x").unwrap();
    fs::write(dir.join("mango.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('m'), Modifiers::NONE).unwrap();
    let row = h.app().cursor.unwrap();
    assert_eq!(h.app().entries[row].name(), "mango.txt");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn permanent_delete_asks_first() {
    let dir = fixture("delete");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    assert!(dir.join("a.txt").exists());
    h.click("dialog-ok").unwrap();
    wait_until(&mut h, "delete", |app| !app.loading && app.dialog.is_none() && !app.entries.iter().any(|e| e.name() == "a.txt"));
    assert!(!dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn breadcrumb_click_navigates() {
    let (dir, dest) = dir_with_dest("crumbs");
    let mut h = harness(&dir);
    go(&mut h, &dest);
    let parent_depth = dir.components().count() - 1;
    h.click(format!("crumb-{parent_depth}").as_str()).unwrap();
    wait_until(&mut h, "listing", |app| !app.loading);
    assert_eq!(h.app().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}
