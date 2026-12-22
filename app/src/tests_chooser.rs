use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    chooser::{CHOOSER_ACCEPT, CHOOSER_CANCEL, CHOOSER_PICKED, ChooseMode, Chooser},
    tests::{fixture, harness_with},
};

fn chooser_fixture(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    fs::write(dir.join("b.txt"), b"b").unwrap();
    dir
}

fn chosen(h: &zelazo::test::Harness<crate::model::FileManager>) -> Option<Vec<std::path::PathBuf>> {
    h.app().chooser.as_ref().unwrap().chosen.lock().unwrap().clone()
}

#[test]
fn a_file_chooser_hands_over_the_double_clicked_file_and_quits() {
    let dir = chooser_fixture("choose-file");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::File)));
    assert!(!h.is_enabled(CHOOSER_ACCEPT).unwrap(), "nothing picked yet");
    h.click("t0-row-0").unwrap();
    h.settle();
    assert!(!h.is_enabled(CHOOSER_ACCEPT).unwrap(), "a folder is no file");
    h.click_times("t0-row-1", 2).unwrap();
    h.settle();
    assert_eq!(chosen(&h), Some(vec![dir.join("a.txt")]));
    assert!(h.take_quit(), "the chooser closes once a file is chosen");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_files_chooser_takes_the_selection_with_open() {
    let dir = chooser_fixture("choose-files");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::Files)));
    h.click("t0-row-1").unwrap();
    h.click_with("t0-row-2", Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(h.text(CHOOSER_PICKED).as_deref(), Some("2 items"));
    h.click(CHOOSER_ACCEPT).unwrap();
    h.settle();
    assert_eq!(chosen(&h), Some(vec![dir.join("a.txt"), dir.join("b.txt")]));
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_chooser_picks_the_folder_shown_and_ignores_files() {
    let dir = chooser_fixture("choose-folder");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::Folder)));
    assert!(
        h.is_enabled(CHOOSER_ACCEPT).unwrap(),
        "the folder shown is the choice when nothing is selected"
    );
    h.click_times("t0-row-1", 2).unwrap();
    h.settle();
    assert!(!h.take_quit(), "opening a file does not choose it");
    assert!(!h.is_enabled(CHOOSER_ACCEPT).unwrap(), "a file is no folder");
    h.click("t0-row-0").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        h.app().tab().current,
        dir.join("sub"),
        "Enter on a folder still enters it"
    );
    h.click(CHOOSER_ACCEPT).unwrap();
    h.settle();
    assert_eq!(chosen(&h), Some(vec![dir.join("sub")]));
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancel_quits_without_a_choice() {
    let dir = chooser_fixture("choose-cancel");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::File)));
    h.click(CHOOSER_CANCEL).unwrap();
    h.settle();
    assert_eq!(chosen(&h), None);
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}
