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

#[test]
fn tab_in_the_rename_popover_renames_and_goes_on_with_the_next_item() {
    let dir = fixture("rename-tab");
    fs::write(dir.join("b.txt"), b"b").unwrap();
    fs::write(dir.join("c.txt"), b"c").unwrap();
    let mut h = harness(&dir);
    start_rename(&mut h, "a.txt", "row");
    h.click(NAME_FIELD).unwrap();
    h.send(Msg::DialogInput("a2.txt".to_owned()));
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::Rename(dir.join("b.txt"))));
    assert_eq!(h.app().dialog_text, "b.txt");
    wait_for(&mut h, "a renamed", |_| dir.join("a2.txt").exists());
    h.rect(POPOVER).unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    h.settle();
    let back = h.app().dialog.clone();
    assert!(
        matches!(&back, Some(crate::model::Dialog::Rename(p)) if p != &dir.join("b.txt")),
        "Shift+Tab with the name unchanged goes back: {back:?}"
    );
    assert!(dir.join("b.txt").exists(), "an unchanged name is not renamed");
    h.send(Msg::DialogInput("bad/name".to_owned()));
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, back, "an invalid name keeps the popover");
    assert!(h.app().error.is_some());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_name_already_in_the_folder_is_hinted_and_cannot_be_confirmed() {
    let dir = fixture("rename-exists");
    let mut h = harness(&dir);
    start_rename(&mut h, "a.txt", "row");
    h.send(Msg::DialogInput("a.txt".to_owned()));
    h.settle();
    h.rect("dialog-name-hint").unwrap_err();
    h.send(Msg::DialogInput("sub".to_owned()));
    h.settle();
    assert_eq!(
        h.text("dialog-name-hint").as_deref(),
        Some("A folder with that name already exists.")
    );
    assert!(!h.is_enabled("dialog-ok").unwrap());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_some(), "Enter does what the disabled button does");
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::Rename(dir.join("a.txt"))));
    assert!(dir.join("a.txt").exists());

    h.send(Msg::DialogCancel);
    h.send(Msg::StartNewFolder);
    h.send(Msg::DialogInput("a.txt".to_owned()));
    h.settle();
    assert_eq!(
        h.text("dialog-name-hint").as_deref(),
        Some("A file with that name already exists.")
    );
    assert!(!h.is_enabled("dialog-ok").unwrap());
    fs::remove_dir_all(&dir).unwrap();
}
