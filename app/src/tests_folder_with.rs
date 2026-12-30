use std::fs;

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
fn new_folder_with_selection_moves_the_items_into_a_folder_named_after_them() {
    let dir = fixture("folder-with");
    fs::write(dir.join("trip-01.jpg"), "1").unwrap();
    fs::write(dir.join("trip-02.jpg"), "2").unwrap();
    let mut h = harness(&dir);
    wait_for(&mut h, "listed", |app| app.tab().len() == 4);
    let first = row_of(&h, "trip-01.jpg").unwrap();
    h.click(format!("t0-row-{first}").as_str()).unwrap();
    let second = row_of(&h, "trip-02.jpg").unwrap();
    h.send(Msg::RowDown {
        row: second,
        modifiers: zelazo::app::Modifiers::CTRL,
        clicks: 1,
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.send(Msg::OpenMenu(100.0, 100.0, Some(second)));
    h.settle();
    h.click(Find::text("New folder with selection...")).unwrap();
    h.settle();
    assert_eq!(h.app().dialog_text, "trip");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "folder listed", |app| app.tab().len() == 3);
    assert!(dir.join("trip/trip-01.jpg").exists());
    assert!(dir.join("trip/trip-02.jpg").exists());
    let selected = h.app().tab().selected_paths();
    assert_eq!(selected, vec![dir.join("trip")], "the new folder is selected");
    assert_eq!(h.app().status_note.as_deref(), Some("Moved 2 items into a new folder"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_entry_is_left_out_of_search_results() {
    let dir = fixture("folder-with-search");
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("a".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() >= 1
    });
    h.send(Msg::OpenMenu(100.0, 100.0, Some(0)));
    h.settle();
    let menu = h.app().menu.as_ref().unwrap();
    assert!(!menu.actions.contains(&crate::menu::Action::NewFolderWith));
    fs::remove_dir_all(&dir).unwrap();
}
