use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::{Dialog, Msg},
    tests::{fixture, harness, wait_for},
};

fn three_files(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    fs::remove_file(dir.join("a.txt")).unwrap();
    for n in ["IMG_1.jpg", "IMG_2.jpg", "notes.txt"] {
        fs::write(dir.join(n), n).unwrap();
    }
    dir
}

#[test]
fn f2_on_several_items_renames_them_by_find_and_replace() {
    let dir = three_files("bulk-replace");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    assert!(matches!(h.app().dialog, Some(Dialog::BulkRename(_))));
    h.click("bulk-modes-tab-1").unwrap();
    h.type_text("bulk-find", "img_").unwrap();
    h.type_text("bulk-replace", "Trip ").unwrap();
    h.settle();
    assert_eq!(h.text("bulk-summary").unwrap(), "2 of 4 names change");
    let changed = (0..4)
        .find(|i| h.text(format!("bulk-row-{i}-from").as_str()).as_deref() == Some("IMG_2.jpg"))
        .unwrap();
    assert_eq!(
        h.text(format!("bulk-row-{changed}-to").as_str()).as_deref(),
        Some("Trip 2.jpg")
    );
    assert_eq!(h.text("bulk-preview-to").as_deref(), Some("New name"));
    h.click("bulk-match-case").unwrap();
    h.settle();
    assert_eq!(h.text("bulk-summary").unwrap(), "0 of 4 names change");
    h.click("bulk-match-case").unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "rename", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "Trip 2.jpg")
    });
    assert!(dir.join("Trip 1.jpg").exists() && dir.join("notes.txt").exists() && dir.join("sub").is_dir());
    h.click("menubar-1").unwrap();
    h.settle();
    assert_eq!(h.text("menubar-1-menu-item-0-label").unwrap(), "Undo rename");
    assert_eq!(h.text("menubar-1-menu-item-1-label").unwrap(), "Redo");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "undo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "IMG_1.jpg")
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn letter_case_mode_changes_names_but_not_extensions() {
    let dir = three_files("bulk-case");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::StartBulkRename);
    h.settle();
    h.click("bulk-modes-tab-2").unwrap();
    h.click("bulk-case-2").unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "rename", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "Notes.txt")
    });
    assert!(dir.join("Img_1.jpg").exists() && dir.join("Sub").is_dir());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn nothing_to_change_keeps_the_rename_button_disabled() {
    let dir = three_files("bulk-same");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::StartBulkRename);
    h.send(Msg::DialogInput("{name}{ext.}".to_owned()));
    h.settle();
    assert_eq!(h.text("bulk-summary").unwrap(), "0 of 4 names change");
    h.click("dialog-ok").unwrap_err();
    h.settle();
    assert!(matches!(h.app().dialog, Some(Dialog::BulkRename(_))));
    fs::remove_dir_all(&dir).unwrap();
}
