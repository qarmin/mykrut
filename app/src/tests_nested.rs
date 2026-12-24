//! A folder picked together with items inside it: in search results, or in folders expanded in the list. What works on
//! files takes the folder alone, as in Nemo; the items inside go with it.

use std::{
    fs,
    path::{Path, PathBuf},
};

use mykrut_core::copy_progress::Op;
use zelazo::test::Harness;

use crate::{
    bulk::{Rule, apply},
    model::{Dialog, FileManager, Msg},
    tests::{fixture, harness, wait_for},
    undo_op::UndoOp,
};

type H = Harness<FileManager>;

/// `sub/inner.txt` and a selection of `sub`, `sub/inner.txt` and `a.txt`.
fn all_picked(name: &str) -> (PathBuf, H) {
    let dir = fixture(name);
    fs::write(dir.join("sub/inner.txt"), b"inner").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetExpandable(true));
    h.settle();
    h.click("t0-row-0-expander").unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 3);
    h.send(Msg::SelectAll);
    h.settle();
    assert_eq!(h.app().tab().selected.len(), 3);
    (dir, h)
}

fn tops(dir: &Path) -> [PathBuf; 2] {
    [dir.join("sub"), dir.join("a.txt")]
}

fn no_faults(h: &mut H) {
    assert_eq!(h.app().error, None);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn a_cut_folder_and_an_item_inside_it_are_moved_without_an_error() {
    let (dir, mut h) = all_picked("nested-move");
    let other = fixture("nested-move-into");
    h.send(Msg::Cut);
    h.send(Msg::Go(other.clone()));
    wait_for(&mut h, "the other folder", |app| {
        app.tab().current == other && !app.tab().loading
    });
    fs::remove_dir(other.join("sub")).unwrap();
    fs::remove_file(other.join("a.txt")).unwrap();
    h.send(Msg::Paste);
    wait_for(&mut h, "the move", |app| app.transfers.is_empty() && !app.tab().loading);
    no_faults(&mut h);
    assert_eq!(fs::read(other.join("sub/inner.txt")).unwrap(), b"inner");
    assert!(other.join("a.txt").exists() && !other.join("inner.txt").exists());
    assert!(!dir.join("sub").exists());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn deleting_compressing_and_dragging_take_the_folder_alone() {
    let (dir, mut h) = all_picked("nested-delete");
    h.send(Msg::StartCompress);
    assert!(matches!(&h.app().dialog, Some(Dialog::Compress(paths)) if *paths == tops(&dir)));
    h.send(Msg::DialogCancel);
    h.send(Msg::StartNewFolderWith);
    assert!(matches!(&h.app().dialog, Some(Dialog::NewFolderWith(paths)) if *paths == tops(&dir)));
    h.send(Msg::DialogCancel);
    h.send(Msg::Pick(crate::folder_pick::PickMsg::Start(Op::Copy)));
    assert_eq!(h.app().folder_pick.as_ref().unwrap().paths, tops(&dir));
    h.send(Msg::Pick(crate::folder_pick::PickMsg::Cancel));
    h.send(Msg::AskDelete);
    assert!(matches!(&h.app().dialog, Some(Dialog::ConfirmDelete(paths)) if *paths == tops(&dir)));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the delete", |app| {
        app.dialog.is_none() && !app.tab().loading && app.tab().len() == 0
    });
    no_faults(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_and_an_item_inside_it_are_renamed_together_and_back() {
    let dir = fixture("nested-rename");
    fs::write(dir.join("sub/subject.txt"), b"x").unwrap();
    let rule = Rule::Replace {
        find: "sub".to_owned(),
        replace: "top".to_owned(),
        match_case: true,
    };
    let paths = [dir.join("sub"), dir.join("sub/subject.txt")];
    let steps = apply(&paths, &rule).unwrap();
    assert!(dir.join("top/topject.txt").exists());
    let undone = UndoOp::Batch(steps).undo();
    assert_eq!(undone.error, None);
    assert!(dir.join("sub/subject.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}
