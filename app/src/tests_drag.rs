//! What a press starts and how it ends: clicks that must not turn into drags, drags of several files, and the
//! places a release may put them.

use std::{fs, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    test::{Harness, Selector},
};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
    tests_band::BESIDE_NAME,
};

type H = Harness<FileManager>;
type Point = (f32, f32);

const ON_NAME: Point = (45.0, 8.0);
const REST_MS: u64 = 1_500;

fn row_key(h: &H, tab: usize, name: &str) -> String {
    let row = h.app().tabs[tab].entries().position(|e| e.name() == name).unwrap();
    format!("t{tab}-row-{row}")
}

fn at_name(h: &mut H, tab: usize, name: &str) -> Point {
    let row = row_key(h, tab, name);
    let rect = h.rect(row.as_str()).unwrap();
    (rect.x + ON_NAME.0, rect.y + ON_NAME.1)
}

fn middle(h: &mut H, key: &str) -> Point {
    let rect = h.rect(key).unwrap();
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

fn point((x, y): Point) -> Selector {
    Selector::Point(x, y)
}

fn drag(h: &mut H, from: Point, onto: Point) {
    h.press_down(point(from)).unwrap();
    h.drag_to(from.0 + 5.0, from.1).unwrap();
    h.drag_to(onto.0, onto.1).unwrap();
    h.settle();
}

fn drop_at(h: &mut H, at: Point) {
    h.release(point(at)).unwrap();
    h.settle();
    assert!(!h.app().drag_files, "the release ends the drag");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

fn selected(h: &H) -> Vec<String> {
    let tab = h.app().tab();
    let chosen = tab.entries().filter(|e| tab.selected.contains(&e.path));
    chosen.map(|e| e.name().to_owned()).collect()
}

/// A folder with `aaa` and `bbb` (each holding a folder `inner`) and four files.
fn folders(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    for folder in ["aaa/inner", "bbb/inner"] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for file in ["f1.txt", "f2.txt", "f3.txt"] {
        fs::write(dir.join(file), file).unwrap();
    }
    dir
}

/// The folder in the left pane, `dir/bbb` in the right one, the left one active.
fn split(dir: &Path) -> H {
    let mut h = harness(dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let right = h.app().split.unwrap()[1];
    h.send(Msg::Activate(right, Box::new(Msg::Go(dir.join("bbb")))));
    h.settle();
    h.send(Msg::Activate(0, Box::new(Msg::Nop)));
    h.settle();
    assert_eq!((h.app().active, right), (0, 1));
    h
}

fn moved_into(h: &mut H, folder: &Path, names: &[&str]) {
    wait_for(h, "the move", |app| {
        app.transfers.is_empty() && names.iter().all(|name| folder.join(name).exists())
    });
}

#[test]
fn after_a_click_nothing_opens_under_the_resting_pointer() {
    let dir = folders("drag-rest");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::SelectTab(0));
    h.settle();
    let at = at_name(&mut h, 0, "aaa");
    h.click(point(at)).unwrap();
    for target in [at_name(&mut h, 0, "bbb"), middle(&mut h, "tab-1")] {
        h.hover(point(target)).unwrap();
        h.advance(REST_MS);
        h.settle();
        assert_eq!(h.app().tab().current, dir);
        assert_eq!(h.app().active, 0);
    }
    assert!(!h.app().drag_files);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragged_files_that_rest_on_a_folder_or_tab_open_nothing() {
    let dir = folders("drag-no-spring");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::SelectTab(0));
    h.settle();
    let from = at_name(&mut h, 0, "f1.txt");
    let onto = at_name(&mut h, 0, "aaa");
    drag(&mut h, from, onto);
    h.advance(REST_MS);
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    let tab = middle(&mut h, "tab-1");
    h.drag_to(tab.0, tab.1).unwrap();
    h.advance(REST_MS);
    h.settle();
    assert_eq!(h.app().active, 0);
    h.drag_to(onto.0, onto.1).unwrap();
    drop_at(&mut h, onto);
    moved_into(&mut h, &dir.join("aaa"), &["f1.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_third_quick_click_does_not_reach_into_the_folder_just_opened() {
    let dir = folders("drag-third");
    let mut h = harness(&dir);
    let at = at_name(&mut h, 0, "aaa");
    for clicks in 1..=3 {
        h.press_at(point(at), Modifiers::NONE, clicks).unwrap();
        h.release_at(point(at), clicks).unwrap();
        wait_for(&mut h, "the listing", |app| !app.tab().loading);
    }
    assert_eq!(h.app().tab().current, dir.join("aaa"));
    assert!(selected(&h).is_empty(), "{:?}", selected(&h));
    let at = at_name(&mut h, 0, "inner");
    h.press_at(point(at), Modifiers::NONE, 1).unwrap();
    h.release_at(point(at), 1).unwrap();
    assert_eq!(selected(&h), ["inner"], "a new click works at once");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_clicked_three_times_starts_once() {
    let dir = folders("drag-start-once");
    let script = dir.join("f1.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetScriptAction(crate::script_prompt::ScriptAction::Run));
    let _ = crate::spawn::LAUNCHED.with(std::cell::RefCell::take);
    let at = at_name(&mut h, 0, "f1.sh");
    h.click_times(point(at), 3).unwrap();
    h.settle();
    let launched = crate::spawn::LAUNCHED.with(std::cell::RefCell::take);
    assert_eq!(launched.len(), 1, "{launched:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_drag_of_one_of_several_selected_files_takes_them_all() {
    let dir = folders("drag-several");
    let mut h = harness(&dir);
    for (name, keys) in [("f1.txt", Modifiers::NONE), ("f3.txt", Modifiers::SHIFT)] {
        let at = at_name(&mut h, 0, name);
        h.click_with(point(at), keys).unwrap();
    }
    assert_eq!(selected(&h), ["f1.txt", "f2.txt", "f3.txt"]);
    let (from, onto) = (at_name(&mut h, 0, "f2.txt"), at_name(&mut h, 0, "aaa"));
    drag(&mut h, from, onto);
    assert_eq!(selected(&h).len(), 3);
    drop_at(&mut h, onto);
    moved_into(&mut h, &dir.join("aaa"), &["f1.txt", "f2.txt", "f3.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_click_on_one_of_several_selected_files_selects_only_it() {
    let dir = folders("drag-narrow");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    let at = at_name(&mut h, 0, "f2.txt");
    h.click(point(at)).unwrap();
    assert_eq!(selected(&h), ["f2.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_held_at_the_press_copies_the_selected_files() {
    let dir = folders("drag-ctrl");
    let mut h = harness(&dir);
    let at = at_name(&mut h, 0, "f1.txt");
    h.click(point(at)).unwrap();
    let (from, onto) = (at_name(&mut h, 0, "f2.txt"), at_name(&mut h, 0, "aaa"));
    h.set_modifiers(Modifiers::CTRL);
    h.press_at(point(from), Modifiers::CTRL, 1).unwrap();
    h.drag_to(onto.0, onto.1).unwrap();
    h.settle();
    assert!(h.app().band.is_none(), "a drag of files, no rubber band");
    drop_at(&mut h, onto);
    h.set_modifiers(Modifiers::NONE);
    moved_into(&mut h, &dir.join("aaa"), &["f1.txt", "f2.txt"]);
    assert!(dir.join("f1.txt").exists() && dir.join("f2.txt").exists(), "copied");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_click_takes_an_item_out_of_the_selection_and_back_in() {
    let dir = folders("drag-ctrl-click");
    let mut h = harness(&dir);
    let at = at_name(&mut h, 0, "f1.txt");
    h.click(point(at)).unwrap();
    for expected in [&["f1.txt", "f2.txt"][..], &["f1.txt"], &["f1.txt", "f2.txt"]] {
        let at = at_name(&mut h, 0, "f2.txt");
        h.click_with(point(at), Modifiers::CTRL).unwrap();
        assert_eq!(selected(&h), expected);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_rubber_band_with_ctrl_adds_to_the_selection() {
    let dir = folders("drag-ctrl-band");
    let mut h = harness(&dir);
    let at = at_name(&mut h, 0, "aaa");
    h.click(point(at)).unwrap();
    let last = row_key(&h, 0, "f3.txt");
    let last = h.rect(last.as_str()).unwrap();
    let below = (last.x + BESIDE_NAME, last.y + last.height + 30.0);
    h.press_at(point(below), Modifiers::CTRL, 1).unwrap();
    h.drag_to(below.0, last.y + 5.0).unwrap();
    h.settle();
    assert_eq!(selected(&h), ["aaa", "f3.txt"]);
    h.release(point((below.0, last.y + 5.0))).unwrap();
    h.click(point(below)).unwrap();
    assert!(selected(&h).is_empty(), "a plain click on empty space clears it");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_release_beside_the_files_moves_nothing() {
    let dir = folders("drag-beside");
    let mut h = harness(&dir);
    for target in ["t0-sort-1", "toolbar", "status-bar"] {
        let from = at_name(&mut h, 0, "f1.txt");
        // as far across as a folder row, so only the height tells them apart; the top line, since crumbs take files
        let onto = (from.0, h.rect(target).unwrap().y + 1.0);
        drag(&mut h, from, onto);
        assert_eq!(h.app().drop_target, None, "{target}");
        drop_at(&mut h, onto);
        assert!(h.app().transfers.is_empty(), "{target}");
        assert!(dir.join("f1.txt").exists(), "{target}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_release_on_the_empty_part_of_the_sidebar_does_not_reach_the_other_pane() {
    let dir = folders("drag-split-side");
    let mut h = split(&dir);
    let from = at_name(&mut h, 0, "f1.txt");
    let bar = h.rect("status-bar").unwrap();
    let onto = (30.0, bar.y - 12.0);
    drag(&mut h, from, onto);
    assert_eq!(h.app().drop_place, None, "nothing of the sidebar is there");
    drop_at(&mut h, onto);
    assert!(h.app().transfers.is_empty());
    assert!(dir.join("f1.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_other_pane_takes_files_in_the_folder_pointed_at_or_in_its_own() {
    let dir = folders("drag-split-folder");
    let mut h = split(&dir);
    let (from, onto) = (at_name(&mut h, 0, "f1.txt"), at_name(&mut h, 1, "inner"));
    drag(&mut h, from, onto);
    assert_eq!(h.app().drop_target, Some((1, 0)));
    drop_at(&mut h, onto);
    moved_into(&mut h, &dir.join("bbb/inner"), &["f1.txt"]);
    h.settle();
    let list = h.rect("files-1").unwrap();
    let (from, onto) = (
        at_name(&mut h, 0, "f2.txt"),
        (list.x + 60.0, list.y + list.height - 30.0),
    );
    drag(&mut h, from, onto);
    assert_eq!(h.app().drop_target, None);
    drop_at(&mut h, onto);
    moved_into(&mut h, &dir.join("bbb"), &["f2.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn escape_ends_a_drag_and_the_release_moves_nothing() {
    let dir = folders("drag-escape");
    let mut h = harness(&dir);
    let (from, onto) = (at_name(&mut h, 0, "f1.txt"), at_name(&mut h, 0, "aaa"));
    drag(&mut h, from, onto);
    assert!(h.app().drag_files);
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(!h.app().drag_files);
    h.rect("drag-ghost").unwrap_err();
    h.drag_to(onto.0 + 4.0, onto.1).unwrap();
    h.settle();
    assert!(
        !h.app().drag_files && h.app().band.is_none(),
        "the rest of the press does nothing"
    );
    drop_at(&mut h, onto);
    assert!(h.app().transfers.is_empty() && dir.join("f1.txt").exists());
    assert_eq!(selected(&h), ["f1.txt"], "Escape ended the drag, not the selection");
    fs::remove_dir_all(&dir).unwrap();
}
