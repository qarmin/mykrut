use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn names(h: &H) -> Vec<String> {
    let root = h.app().tab().current.clone();
    h.app()
        .tab()
        .entries()
        .map(|e| e.path.strip_prefix(&root).unwrap().display().to_string())
        .collect()
}

fn expandable_fixture(name: &str) -> (std::path::PathBuf, H) {
    let dir = fixture(name);
    fs::write(dir.join("sub/inner.txt"), b"x").unwrap();
    fs::create_dir(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/deep.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetExpandable(true));
    h.settle();
    (dir, h)
}

#[test]
fn the_expander_lists_a_folder_indented_under_it_and_folds_it_again() {
    let (dir, mut h) = expandable_fixture("expand-click");
    h.click("t0-row-0-expander").unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 4);
    assert_eq!(names(&h), ["sub", "sub/deeper", "sub/inner.txt", "a.txt"]);
    let parent = h.rect("t0-row-0-name").unwrap();
    let child = h.rect("t0-row-2-name").unwrap();
    assert!(child.x > parent.x, "the child {child:?} is indented past {parent:?}");
    assert!(h.app().tab().selected.is_empty(), "the expander selects nothing");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click("t0-row-1-expander").unwrap();
    wait_for(&mut h, "grandchildren", |app| app.tab().len() == 5);
    assert_eq!(names(&h)[2], "sub/deeper/deep.txt");
    h.send(Msg::Refresh);
    wait_for(&mut h, "relisted after a reload", |app| {
        !app.tab().loading && app.tab().len() == 5
    });

    h.click("t0-row-0-expander").unwrap();
    h.settle();
    assert_eq!(names(&h), ["sub", "a.txt"]);
    assert!(
        h.app().tab().expanded.is_empty(),
        "folding a folder folds the ones inside"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn right_expands_left_steps_to_the_parent_and_then_folds() {
    let (dir, mut h) = expandable_fixture("expand-keys");
    h.click("t0-row-0").unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 4);
    assert_eq!(h.app().tab().cursor, Some(0), "the cursor stays on the folder");
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().selected_paths(), [dir.join("sub/inner.txt")]);
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().selected_paths(), [dir.join("sub")]);
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(names(&h), ["sub", "a.txt"]);

    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    wait_for(&mut h, "expanded again", |app| app.tab().len() == 4);
    h.send(Msg::Go(dir.join("sub")));
    wait_for(&mut h, "entered", |app| !app.tab().loading);
    assert!(h.app().tab().expanded.is_empty(), "another folder starts folded");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_the_setting_rows_have_no_expander() {
    let dir = fixture("expand-off");
    let mut h = harness(&dir);
    h.rect("t0-row-0-expander").unwrap_err();
    h.send(Msg::SetExpandable(true));
    h.settle();
    h.rect("t0-row-0-expander").unwrap();
    h.rect("t0-row-1-expander").unwrap();
    h.send(Msg::SetExpandable(false));
    h.settle();
    h.rect("t0-row-0-expander").unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reload_keeps_what_is_selected_inside_an_expanded_folder() {
    let (dir, mut h) = expandable_fixture("expand-selection");
    h.click("t0-row-0-expander").unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 4);
    h.click("t0-row-2").unwrap();
    h.settle();
    let picked = [dir.join("sub/inner.txt")];
    assert_eq!(h.app().tab().selected_paths(), picked);
    let mut dropped = false;
    h.send(Msg::Refresh);
    wait_for(&mut h, "listed again", |app| {
        dropped |= app.tab().selected.is_empty();
        !app.tab().loading && app.tab().len() == 4
    });
    h.settle();
    assert!(!dropped, "the selection was gone for a while");
    assert_eq!(h.app().tab().selected_paths(), picked);
    assert_eq!(h.app().tab().cursor, Some(2));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn changes_inside_an_expanded_folder_show_by_themselves() {
    let (dir, mut h) = expandable_fixture("expand-watch");
    h.send(Msg::SetAutoRefresh(true));
    h.click("t0-row-0-expander").unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 4);
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&dir.join("sub")));
    fs::write(dir.join("sub/later.txt"), b"x").unwrap();
    wait_for(&mut h, "the new file", |app| app.tab().len() == 5);
    assert_eq!(
        names(&h),
        ["sub", "sub/deeper", "sub/inner.txt", "sub/later.txt", "a.txt"]
    );
    fs::remove_dir_all(dir.join("sub")).unwrap();
    wait_for(&mut h, "the folder is gone", |app| app.tab().len() == 1);
    assert!(h.app().status_note.is_none(), "{:?}", h.app().status_note);
    h.send(Msg::SetAutoRefresh(false));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_icon_view_shows_the_folder_only() {
    let (dir, mut h) = expandable_fixture("expand-icons");
    h.click("t0-row-0-expander").unwrap();
    wait_for(&mut h, "children listed", |app| app.tab().len() == 4);
    h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
    h.settle();
    assert_eq!(names(&h), ["sub", "a.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}
