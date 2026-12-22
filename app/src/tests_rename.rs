use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    dialogs::NAME_FIELD,
    model::Msg,
    tests::{fixture, harness, wait_for},
};

const POPOVER: &str = "rename-popover";
const MODAL: &str = "dialog-backdrop";

fn start_rename(h: &mut zelazo::test::Harness<crate::model::FileManager>, name: &str, key: &str) -> usize {
    let index = h.app().tab().entries().position(|e| e.name() == name).unwrap();
    h.click(format!("t0-{key}-{index}").as_str()).unwrap();
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    index
}

#[test]
fn f2_renames_in_a_popover_under_the_row_and_enter_applies_it() {
    let dir = fixture("rename-popover");
    let mut h = harness(&dir);
    let index = start_rename(&mut h, "a.txt", "row");
    h.rect(MODAL).expect_err("no modal dialog while the row is on screen");
    let row = h.rect(format!("t0-row-{index}").as_str()).unwrap();
    let popover = h.rect(POPOVER).unwrap();
    assert!(popover.y >= row.y + row.height, "{popover:?} hangs under {row:?}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(NAME_FIELD).unwrap();
    h.settle();
    assert!(h.app().dialog.is_some(), "a click into the field keeps the popover");
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt")]);
    h.send(Msg::DialogInput("b.txt".to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "renamed", |app| {
        app.tab().entries().any(|e| e.name() == "b.txt")
    });
    h.rect(POPOVER).unwrap_err();
    assert!(dir.join("b.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_rename_popover_closes_without_renaming_on_escape_or_a_press_outside() {
    let dir = fixture("rename-popover-cancel");
    let mut h = harness(&dir);
    start_rename(&mut h, "a.txt", "row");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());

    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.rect(POPOVER).unwrap();
    h.click("t0-sort-0").unwrap();
    h.settle();
    assert!(h.app().dialog.is_none(), "a press outside closes it");
    assert!(dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_the_grid_the_rename_popover_hangs_under_the_cell() {
    let dir = fixture("rename-popover-grid");
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    let index = start_rename(&mut h, "sub", "cell");
    let cell = h.rect(format!("t0-cell-{index}").as_str()).unwrap();
    let popover = h.rect(POPOVER).unwrap();
    assert!(popover.y >= cell.y + cell.height, "{popover:?} hangs under {cell:?}");
    assert_eq!(h.text("rename-popover-title").as_deref(), Some("Rename folder"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
