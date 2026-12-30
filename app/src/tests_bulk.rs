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

#[test]
fn a_template_takes_dates_from_the_files_and_a_part_button_writes_at_the_caret() {
    let dir = three_files("bulk-facts");
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_hours(476_266);
    for name in ["IMG_1.jpg", "IMG_2.jpg"] {
        fs::File::options()
            .write(true)
            .open(dir.join(name))
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::StartBulkRename);
    h.send(Msg::DialogInput(" {name}{ext.}".to_owned()));
    h.settle();
    h.click("dialog-name").unwrap();
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.settle();
    let date = crate::bulk_facts::Part::all()
        .position(|part| part.token() == "{date}")
        .unwrap();
    h.click(format!("bulk-part-{date}").as_str()).unwrap();
    wait_for(&mut h, "the dates", |app| matches!(app.bulk.preview, Some(Ok(_))));
    assert_eq!(h.app().dialog_text, "{date} {name}{ext.}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "rename", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "2024-05-01 IMG_1.jpg")
    });
    assert!(dir.join("2024-05-01 IMG_2.jpg").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_names_are_checked_on_a_worker_and_the_last_ones_typed_win() {
    use zelazo::app::App as _;
    let dir = three_files("bulk-worker");
    fs::write(dir.join("taken.txt"), "").unwrap();
    let mut app = crate::model::FileManager::new(dir.clone());
    drop(app.update(Msg::StartBulkRename));
    app.dialog = Some(Dialog::BulkRename(vec![dir.join("notes.txt")]));
    app.bulk = crate::bulk::BulkForm::default();
    drop(app.update(Msg::DialogInput("taken.txt".to_owned())));
    assert_eq!(app.bulk.preview, None, "the window does not wait for the disk");
    fs::remove_dir_all(&dir).unwrap();

    let dir = three_files("bulk-last");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::StartBulkRename);
    for text in ["same", "x{idx}", "{idx}-{name}{ext.}"] {
        h.send(Msg::DialogInput(text.to_owned()));
    }
    h.settle();
    assert_eq!(h.text("bulk-summary").unwrap(), "4 of 4 names change");
    assert!(h.text("bulk-row-0-to").unwrap().starts_with("1-"));
    fs::remove_dir_all(&dir).unwrap();
}
