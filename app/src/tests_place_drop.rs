use std::fs;

use zelazo::test::{Harness, Selector};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

fn drag_onto(h: &mut Harness<FileManager>, name: &str, target: &str) {
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap();
    let key = format!("t0-row-{row}");
    h.click(key.as_str()).unwrap();
    h.settle();
    let from = h.rect(key.as_str()).unwrap();
    let place = h.rect(target).unwrap();
    let onto = (place.x + place.width / 2.0, place.y + place.height / 2.0);
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(onto.0, onto.1).unwrap();
    h.settle();
    assert!(
        h.app().drop_place.is_some(),
        "the entry under the files is the drop target"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.release(Selector::Point(onto.0, onto.1)).unwrap();
    h.settle();
    assert_eq!(h.app().drop_place, None);
}

#[test]
fn files_dropped_on_a_bookmark_move_into_its_folder() {
    let dir = fixture("drop-bookmark");
    let mut h = harness(&dir);
    let sub = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "sub"))
        .unwrap();
    h.click(format!("t0-row-{sub}").as_str()).unwrap();
    h.send(Msg::AddBookmark);
    h.settle();
    let index = h
        .app()
        .bookmarks
        .entries
        .iter()
        .position(|b| b.path == dir.join("sub").to_string_lossy())
        .unwrap();
    drag_onto(&mut h, "a.txt", &format!("place-{}", 1000 + index));
    wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dir.join("sub/a.txt").exists()
    });
    assert!(!dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_dropped_on_trash_are_trashed() {
    let dir = fixture("drop-trash");
    let mut h = harness(&dir);
    let trash = h
        .app()
        .places
        .iter()
        .position(|p| Some(&p.path) == mykrut_core::trash_io::trash_files_dir().as_ref());
    let trash = trash.expect("the sidebar has Trash");
    drag_onto(&mut h, "a.txt", &format!("place-{trash}"));
    wait_for(&mut h, "trashed", |_| !dir.join("a.txt").exists());
    h.send(Msg::Undo);
    wait_for(&mut h, "restored by undo", |_| dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}
