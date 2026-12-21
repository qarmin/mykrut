use std::fs;

use zelazo::test::{Harness, Selector};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

fn row_of(h: &Harness<FileManager>, name: &str) -> usize {
    (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap()
}

/// Presses the selected row `name` and returns the point pressed.
fn start_dragging(h: &mut Harness<FileManager>, name: &str) -> (f32, f32) {
    let row = row_of(h, name);
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    let from = h.rect(format!("t0-row-{row}").as_str()).unwrap();
    let at = (from.x + 40.0, from.y + 5.0);
    h.press_down(Selector::Point(at.0, at.1)).unwrap();
    at
}

#[test]
fn a_folder_springs_open_under_resting_files_and_takes_them_on_its_background() {
    let dir = fixture("spring-folder");
    fs::write(dir.join("note.txt"), b"x").unwrap();
    let inbox = dir.join("inbox");
    fs::create_dir(&inbox).unwrap();
    let mut h = harness(&dir);
    let from = start_dragging(&mut h, "note.txt");
    let folder = row_of(&h, "inbox");
    let onto = h.rect(format!("t0-row-{folder}").as_str()).unwrap();
    h.drag_to(onto.x + 40.0, onto.y + 5.0).unwrap();
    h.advance(300);
    assert_eq!(h.app().tab().current, dir, "a short rest opens nothing");
    h.advance(1_000);
    wait_for(&mut h, "the folder", |app| {
        app.tab().current == inbox && !app.tab().loading
    });
    assert!(h.app().drag_files, "the drag goes on in the opened folder");
    let list = h.rect("t0-files-pane").unwrap();
    let spot = (from.0, list.y + list.height - 20.0);
    h.drag_to(spot.0, spot.1).unwrap();
    h.release(Selector::Point(spot.0, spot.1)).unwrap();
    wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && inbox.join("note.txt").exists()
    });
    assert!(!dir.join("note.txt").exists());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_that_leave_a_folder_before_it_springs_keep_the_view() {
    let dir = fixture("spring-leave");
    fs::write(dir.join("note.txt"), b"x").unwrap();
    fs::create_dir(dir.join("inbox")).unwrap();
    let mut h = harness(&dir);
    let from = start_dragging(&mut h, "note.txt");
    let folder = row_of(&h, "inbox");
    let onto = h.rect(format!("t0-row-{folder}").as_str()).unwrap();
    h.drag_to(onto.x + 40.0, onto.y + 5.0).unwrap();
    h.advance(300);
    h.drag_to(from.0, from.1).unwrap();
    h.advance(1_000);
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.release(Selector::Point(from.0, from.1)).unwrap();
    h.settle();
    assert!(
        dir.join("note.txt").exists(),
        "dropped back where it came from: nothing moves"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_tab_comes_to_the_front_under_resting_files_and_takes_them() {
    let dir = fixture("spring-tab");
    fs::write(dir.join("note.txt"), b"x").unwrap();
    let dest = dir.join("dest");
    fs::create_dir(&dest).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::Go(dest.clone()));
    h.send(Msg::SelectTab(0));
    h.settle();
    start_dragging(&mut h, "note.txt");
    let tab = h.rect("tab-1").unwrap();
    h.drag_to(tab.x + tab.width / 2.0, tab.y + tab.height / 2.0).unwrap();
    h.advance(1_000);
    h.settle();
    assert_eq!(h.app().active, 1);
    let pane = format!("t{}-files-pane", h.app().active);
    let list = h.rect(pane.as_str()).unwrap();
    let spot = (list.x + 60.0, list.y + list.height - 20.0);
    h.drag_to(spot.0, spot.1).unwrap();
    h.release(Selector::Point(spot.0, spot.1)).unwrap();
    wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dest.join("note.txt").exists()
    });
    fs::remove_dir_all(&dir).unwrap();
}
