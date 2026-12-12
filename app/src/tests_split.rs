use std::fs;

use zelazo_app::Key;

use crate::model::Msg;
use crate::tests::{fixture, harness};

#[test]
fn split_view_shows_two_panes_and_clicking_the_other_activates_it() {
    let dir = fixture("split");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!(h.app().split, Some([0, 1]));
    assert_eq!(h.app().active, 0);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.rect("t1-row-1").unwrap();
    h.click("t1-row-1").unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn f5_copies_the_selection_into_the_other_pane_folder() {
    let dir = fixture("split-copy");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.send(Msg::Activate(1, Box::new(Msg::Go(dir.join("sub")))));
    h.settle();
    h.send(Msg::SelectTab(0));
    h.settle();
    h.click("t0-row-1").unwrap();
    h.press_key(Key::F(5), zelazo_app::Modifiers { shift: true, ..Default::default() }).unwrap();
    h.settle();
    assert!(dir.join("sub/a.txt").exists());
    assert!(dir.join("a.txt").exists());
    assert_eq!(h.app().split, Some([0, 1]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_a_tab_leaves_split_view() {
    let dir = fixture("split-close");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.send(Msg::CloseTab(1));
    h.settle();
    assert_eq!(h.app().split, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/split.png for a visual check"]
fn split_screenshot() {
    let dir = fixture("split-shot");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.save_png(std::path::Path::new("../tmp/split.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
