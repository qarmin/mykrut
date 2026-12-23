use std::{fs, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    dialogs::NAME_FIELD,
    model::{FileManager, Msg},
    path_bar::PATH_FIELD,
    tests::{fixture, harness},
};

const MENU: &str = "text-menu";
const COPY: usize = 1;
const PASTE: usize = 2;
const SELECT_ALL: usize = 3;

fn pick_from_menu(h: &mut Harness<FileManager>, field: &str, item: usize) {
    h.context_click(field).unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(format!("{MENU}-item-{item}").as_str()).unwrap();
    h.settle();
    h.rect(MENU).unwrap_err();
}

fn ctrl(h: &mut Harness<FileManager>, letter: char) {
    h.press_key(Key::Char(letter), Modifiers::CTRL).unwrap();
    h.settle();
}

fn names(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

/// The path field with a file selected and copied behind it.
fn path_field(dir: &Path) -> Harness<FileManager> {
    let mut h = harness(dir);
    let index = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
    h.click(format!("t0-row-{index}").as_str()).unwrap();
    ctrl(&mut h, 'c');
    ctrl(&mut h, 'l');
    h.click(PATH_FIELD).unwrap();
    h
}

#[test]
fn the_editing_keys_in_the_path_field_edit_its_text_and_not_the_files() {
    let dir = fixture("field-keys");
    let mut h = path_field(&dir);
    let before = names(&dir);
    h.set_clipboard("typed");
    ctrl(&mut h, 'a');
    ctrl(&mut h, 'v');
    assert_eq!(h.text(PATH_FIELD).as_deref(), Some("typed"));
    ctrl(&mut h, 'a');
    ctrl(&mut h, 'x');
    assert_eq!(h.text(PATH_FIELD).as_deref(), Some(""));
    assert_eq!(h.clipboard().as_deref(), Some("typed"));
    ctrl(&mut h, 'z');
    assert_eq!(h.text(PATH_FIELD).as_deref(), Some("typed"));
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    h.type_text(PATH_FIELD, "_").unwrap();
    assert_eq!(h.text(PATH_FIELD).as_deref(), Some("t_yped"));
    assert_eq!(names(&dir), before, "nothing was pasted into the folder");
    assert_eq!(h.app().tab().selected_paths().len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_editing_keys_in_the_rename_popover_edit_the_name() {
    let dir = fixture("field-rename");
    let mut h = harness(&dir);
    let index = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
    h.click(format!("t0-row-{index}").as_str()).unwrap();
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.set_clipboard("other");
    ctrl(&mut h, 'v');
    assert_eq!(h.text(NAME_FIELD).as_deref(), Some("other.txt"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shortcuts_that_edit_no_text_work_while_a_field_has_the_focus() {
    let dir = fixture("field-shortcuts");
    let mut h = path_field(&dir);
    ctrl(&mut h, 't');
    assert_eq!(h.app().tabs.len(), 2);
    h.send(Msg::SearchOpen);
    h.settle();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().tab().search.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_right_button_opens_a_menu_that_works_on_the_text_in_every_kind_of_field() {
    let dir = fixture("field-menu");
    let mut h = path_field(&dir);
    pick_from_menu(&mut h, PATH_FIELD, SELECT_ALL);
    pick_from_menu(&mut h, PATH_FIELD, COPY);
    assert_eq!(h.clipboard().as_deref(), Some(dir.display().to_string().as_str()));

    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    h.set_clipboard("pasted");
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    pick_from_menu(&mut h, NAME_FIELD, PASTE);
    assert_eq!(
        h.text(NAME_FIELD).as_deref(),
        Some("pasted.txt"),
        "the popover stays open"
    );
    h.context_click(NAME_FIELD).unwrap();
    h.settle();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    h.rect(MENU).unwrap_err();
    assert!(h.app().dialog.is_some(), "Escape closed only the menu");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());

    h.send(Msg::StartNewFolder);
    h.settle();
    h.context_click(NAME_FIELD).unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    h.rect(MENU).unwrap_err();
    assert!(h.app().dialog.is_some(), "nor the dialog under it");
    pick_from_menu(&mut h, NAME_FIELD, SELECT_ALL);
    pick_from_menu(&mut h, NAME_FIELD, PASTE);
    assert_eq!(h.text(NAME_FIELD).as_deref(), Some("pasted"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn text_typed_after_ctrl_l_replaces_the_path_and_after_ctrl_f_the_old_query() {
    let dir = fixture("field-replace");
    let mut h = harness(&dir);
    ctrl(&mut h, 'l');
    h.type_text(PATH_FIELD, "/x").unwrap();
    assert_eq!(h.text(PATH_FIELD).as_deref(), Some("/x"));
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    ctrl(&mut h, 'f');
    h.type_text("t0-search", "one").unwrap();
    h.settle();
    ctrl(&mut h, 'f');
    h.type_text("t0-search", "two").unwrap();
    h.settle();
    assert_eq!(h.text("t0-search").as_deref(), Some("two"));
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    h.send(Msg::ShowStarred);
    h.settle();
    ctrl(&mut h, 'f');
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.type_text("t0-search", "in a list").unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
