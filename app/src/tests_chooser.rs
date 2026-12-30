use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    chooser::{
        CHOOSER_ACCEPT, CHOOSER_CANCEL, CHOOSER_FILTER, CHOOSER_NEW_FOLDER, CHOOSER_PICKED, ChooseMode, Chooser,
    },
    chooser_save::{CHOOSER_NAME, CHOOSER_NOTE},
    model::Msg,
    tests::{fixture, harness, harness_with},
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
    h.click("t0-row-0").unwrap();
    h.click_with("t0-row-1", Modifiers::CTRL).unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(!h.take_quit(), "Enter on a folder and a file chooses nothing");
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
    h.click(CHOOSER_NEW_FOLDER).unwrap();
    h.settle();
    assert_eq!(
        h.app().dialog,
        Some(crate::model::Dialog::NewFolder),
        "a folder chooser can make a folder"
    );
    h.send(Msg::DialogCancel);
    h.settle();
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

#[test]
fn a_save_chooser_names_a_new_file_and_asks_twice_for_one_already_there() {
    let dir = chooser_fixture("choose-save");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::Save)));
    assert!(!h.is_enabled(CHOOSER_ACCEPT).unwrap(), "no name yet");
    h.send(Msg::ChooserName("a/b".to_owned()));
    h.settle();
    assert!(!h.is_enabled(CHOOSER_ACCEPT).unwrap(), "a slash is refused");
    h.click("t0-row-2").unwrap();
    h.settle();
    assert_eq!(
        h.app().chooser.as_ref().unwrap().name,
        "b.txt",
        "a click on a file lends its name"
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        h.app().chooser.as_ref().unwrap().name,
        "a.txt",
        "so does a step onto it"
    );
    h.click_times("t0-row-1", 2).unwrap();
    h.settle();
    assert_eq!(
        h.app().chooser.as_ref().unwrap().name,
        "a.txt",
        "opening a file lends its name"
    );
    h.click(CHOOSER_ACCEPT).unwrap();
    h.settle();
    assert!(!h.take_quit(), "the first Save over a file only warns");
    assert!(h.text(CHOOSER_NOTE).is_some_and(|t| t.contains("Save again")));
    h.click(CHOOSER_ACCEPT).unwrap();
    h.settle();
    assert_eq!(chosen(&h), Some(vec![dir.join("a.txt")]));
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_save_chooser_enters_a_folder_named_in_the_field() {
    let dir = chooser_fixture("choose-save-dir");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::Save)));
    h.send(Msg::ChooserName("sub".to_owned()));
    h.send(Msg::ChooserAccept);
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    assert!(!h.take_quit());
    h.send(Msg::ChooserName("new.txt".to_owned()));
    h.send(Msg::ChooserAccept);
    h.settle();
    assert_eq!(chosen(&h), Some(vec![dir.join("sub/new.txt")]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn escape_with_nothing_selected_cancels_the_chooser() {
    let dir = chooser_fixture("choose-escape");
    let mut h = harness_with(&dir, |app| app.chooser = Some(Chooser::new(ChooseMode::File)));
    h.click("t0-row-1").unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(!h.take_quit(), "the first Escape clears the selection");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.take_quit());
    assert_eq!(chosen(&h), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_chooser_filter_lists_folders_and_the_matching_files_only() {
    let dir = chooser_fixture("choose-filter");
    fs::write(dir.join("c.png"), b"c").unwrap();
    let h = harness_with(&dir, |app| {
        let mut chooser = Chooser::new(ChooseMode::Files);
        assert!(chooser.set_filter("*.png; *.jpg"));
        app.chooser = Some(chooser);
    });
    let names: Vec<String> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(names, ["sub", "c.png"]);
    assert_eq!(h.text(CHOOSER_FILTER).as_deref(), Some("*.png; *.jpg"));
    assert!(!Chooser::new(ChooseMode::File).set_filter(" ; "), "no glob, no filter");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_name_to_save_keeps_its_room_in_a_narrow_window_when_a_note_shows() {
    let (root, home) = crate::tests_screens::sandbox("narrow-save");
    let mut h = harness(&home);
    crate::screens::all()
        .find(|screen| screen.id == crate::screens_edit::id::CHOOSER_SAVE)
        .unwrap()
        .show(&mut h, &home);
    h.resize(700, 500);
    h.settle();
    let (name, note) = (h.rect(CHOOSER_NAME).unwrap(), h.rect(CHOOSER_NOTE).unwrap());
    assert!(name.width > 120.0, "{name:?}");
    assert!(note.y + note.height <= name.y, "{note:?} over {name:?}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = std::fs::remove_dir_all(&root);
}
