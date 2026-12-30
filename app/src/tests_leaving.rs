//! Closing the window while something runs.

use std::fs;

use mykrut_core::Op;
use zelazo::app::{App, Key, Modifiers};

use crate::{
    model::{Dialog, Msg},
    tests::{fixture, harness, wait_for},
};

#[test]
fn closing_during_a_transfer_asks_first_and_then_waits_for_its_end() {
    let dir = fixture("leaving");
    let dest = dir.join("sub");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dest);
    assert_eq!(h.app().close_requested(), None, "nothing runs, so nothing is asked");
    h.send(Msg::Quit);
    assert!(h.take_quit());

    // the question about the name keeps the move running
    h.send(Msg::PasteFilesInto(dest.clone(), vec![dir.join("a.txt")], Op::Move));
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    assert_eq!(h.app().close_requested(), Some(Msg::Quit));
    h.send(Msg::Quit);
    h.settle();
    assert!(!h.take_quit());
    assert_eq!(h.app().dialog, Some(Dialog::ConfirmLeave));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, None);
    assert!(
        h.app().conflicting().is_some(),
        "Escape answers the question about closing only"
    );

    h.send(Msg::Quit);
    h.settle();
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "the end of the move", |app| app.transfers.is_empty());
    h.settle();
    assert!(h.take_quit(), "closes by itself once the work has stopped");
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_still_loading_offers_nothing_of_the_one_just_left() {
    let dir = fixture("loading-stale");
    crate::tests::isolate_cache();
    let mut app = crate::model::FileManager::new(dir.clone());
    app.tab_mut().all = mykrut_core::LocalFs::list_sync(&dir).unwrap();
    let shown = app.shown();
    app.tab_mut().rebuild(&shown);
    app.tab_mut().select_all();
    assert_eq!(app.tab().selected_paths().len(), 2);
    drop(app.tab_mut().navigate(dir.join("sub"), true));
    app.tab_mut().select_all();
    assert!(
        app.tab().selected_paths().is_empty(),
        "{:?}",
        app.tab().selected_paths()
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_while_a_step_is_being_undone_asks_first() {
    let dir = fixture("leaving-undo");
    crate::tests::isolate_cache();
    let mut app = crate::model::FileManager::new(dir.clone());
    let (from, to) = (dir.join("old.txt"), dir.join("a.txt"));
    app.record(crate::undo_op::UndoOp::Rename { from, to });
    drop(app.apply(Msg::Undo));
    assert_eq!(app.close_requested(), Some(Msg::Quit));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_question_of_a_transfer_waits_for_the_open_dialog_and_escape_closes_one_thing() {
    let dir = fixture("question-later");
    let dest = dir.join("sub");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dest);
    h.send(Msg::StartNewFolder);
    h.settle();
    h.send(Msg::DialogInput("made".to_owned()));
    h.send(Msg::PasteFilesInto(dest.clone(), vec![dir.join("a.txt")], Op::Move));
    wait_for(&mut h, "the question", |app| app.conflicting().is_some());
    h.settle();
    assert!(h.rect("conflict-replace").is_err(), "not over the dialog in use");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the new folder", |_| dest.join("made").is_dir());
    assert_eq!(
        fs::read(dest.join("a.txt")).unwrap(),
        b"old",
        "Enter was for the dialog"
    );
    h.settle();
    h.rect("conflict-replace").unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the end", |app| app.transfers.is_empty());

    h.send(Msg::PasteFilesInto(dest.clone(), vec![dir.join("a.txt")], Op::Move));
    h.send(Msg::OpenSettings);
    wait_for(&mut h, "the question", |app| app.conflicting().is_some());
    h.settle();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(!h.app().settings_open);
    assert!(h.app().conflicting().is_some(), "Escape was for the settings");
    h.rect("conflict-replace").unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the end", |app| app.transfers.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}
