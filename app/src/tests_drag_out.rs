use std::fs;

use zelazo::{
    app::{DragAction, DragOutcome, Modifiers},
    test::Selector,
};

use crate::{
    drag_out::OutDrag,
    model::FileManager,
    tests::{fixture, harness},
};

type H = zelazo::test::Harness<FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap()
}

/// Presses the selected `name` and drags it past the left edge of the window, holding `held`.
fn drag_out_of_window(h: &mut H, name: &str, held: Modifiers) {
    let row = format!("t0-row-{}", row_of(h, name));
    h.click(row.as_str()).unwrap();
    h.settle();
    let from = h.rect(row.as_str()).unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.set_modifiers(held);
    h.drag_to(from.x + 20.0, from.y + 5.0).unwrap();
    h.drag_to(-30.0, from.y + 5.0).unwrap();
    h.settle();
}

#[test]
fn a_selected_file_dragged_past_the_window_edge_goes_on_as_a_drag_to_other_applications() {
    let dir = fixture("drag-out");
    let mut h = harness(&dir);
    drag_out_of_window(&mut h, "a.txt", Modifiers::default());
    assert_eq!(h.app().drag_out, OutDrag::Running);
    assert!(
        h.app().status().contains("to another application"),
        "{}",
        h.app().status()
    );
    assert!(
        h.text("drag-ghost-label").is_none(),
        "the ghost stays behind at the edge"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.release(Selector::Point(-30.0, 40.0)).unwrap();
    h.settle();
    let drag = h.finish_file_drag(DragOutcome::Dropped(DragAction::Copy)).unwrap();
    assert_eq!(drag.files, [dir.join("a.txt")]);
    assert_eq!(drag.preferred(), DragAction::Copy);
    h.settle();
    assert_eq!(h.app().drag_out, OutDrag::Inside);
    assert!(!h.app().drag_files);
    assert!(dir.join("a.txt").exists(), "a copy elsewhere keeps the file");
    assert!(!h.app().status().contains("Dragging"), "{}", h.app().status());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shift_offers_a_move_first_and_a_move_drop_reloads_the_folder_the_files_left() {
    let dir = fixture("drag-out-move");
    let mut h = harness(&dir);
    drag_out_of_window(&mut h, "a.txt", Modifiers::SHIFT);
    h.release(Selector::Point(-30.0, 40.0)).unwrap();
    h.set_modifiers(Modifiers::default());
    // The receiver moves the file itself.
    fs::remove_file(dir.join("a.txt")).unwrap();
    let drag = h.finish_file_drag(DragOutcome::Dropped(DragAction::Move)).unwrap();
    assert_eq!(drag.preferred(), DragAction::Move);
    crate::tests::wait_for(&mut h, "reload", |app| {
        (0..app.tab().len()).all(|i| app.tab().entry(i).is_none_or(|e| e.name() != "a.txt"))
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_a_platform_drag_the_files_stay_a_drag_inside_the_window() {
    let dir = fixture("drag-out-unsupported");
    let mut h = harness(&dir);
    drag_out_of_window(&mut h, "a.txt", Modifiers::default());
    h.finish_file_drag(DragOutcome::Unsupported).unwrap();
    h.settle();
    assert_eq!(h.app().drag_out, OutDrag::Unsupported);
    assert!(h.app().drag_files);
    let sub_row = format!("t0-row-{}", row_of(&h, "sub"));
    let sub = h.rect(sub_row.as_str()).unwrap();
    h.drag_to(sub.x + 40.0, sub.y + 5.0).unwrap();
    h.settle();
    assert!(
        h.finish_file_drag(DragOutcome::Cancelled).is_none(),
        "no second platform drag"
    );
    h.release(Selector::Point(sub.x + 40.0, sub.y + 5.0)).unwrap();
    crate::tests::wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dir.join("sub/a.txt").exists()
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_dropped_back_into_the_folder_they_are_in_are_left_alone() {
    let dir = fixture("drag-out-back");
    let mut h = harness(&dir);
    h.drop_files("t0-files-pane", vec![dir.join("a.txt")]).unwrap();
    h.settle();
    assert!(h.app().transfers.is_empty());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3, "no copy of a.txt beside it");
    fs::remove_dir_all(&dir).unwrap();
}
