//! Two folders side by side in one window.

use std::fs;

use zelazo::app::Key;

use crate::{
    model::Msg,
    tests::{fixture, harness, wait_for},
};

#[test]
fn split_view_shows_two_panes_and_clicking_the_other_activates_it() {
    let dir = fixture("split");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!(h.app().split, Some([0, 1]));
    assert_eq!(h.app().active, 0);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let before = pane_mark_fills(&mut h);
    assert_ne!(before[0], before[1], "only the active pane's line is accented");
    h.rect("t1-row-1").unwrap();
    h.click("t1-row-1").unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt")]);
    assert_eq!(pane_mark_fills(&mut h), [before[1].clone(), before[0].clone()]);
    fs::remove_dir_all(&dir).unwrap();
}

/// The fill of the line above each pane, left pane first.
fn pane_mark_fills(h: &mut zelazo::test::Harness<crate::model::FileManager>) -> [String; 2] {
    let tree = h.tree_painted().unwrap();
    ["t0-pane-mark", "t1-pane-mark"].map(|key| {
        let node = tree.nodes.iter().find(|n| n.key.as_str() == key).unwrap();
        node.paint.as_ref().and_then(|p| p.fill.clone()).unwrap()
    })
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
    h.press_key(
        Key::F(5),
        zelazo::app::Modifiers {
            shift: true,
            ..Default::default()
        },
    )
    .unwrap();
    wait_for(&mut h, "the copy", |_| dir.join("sub/a.txt").exists());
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

#[test]
fn dragging_the_divider_resizes_the_panes() {
    let dir = fixture("divider");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let before = h.rect("pane-0").unwrap();
    h.drag("split-panes-divider", "t1-files-pane").unwrap();
    h.settle();
    let after = h.rect("pane-0").unwrap();
    assert!(after.width > before.width, "{before:?} -> {after:?}");
    assert!(h.app().split_ratio > 0.5);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/split.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_one_path_bar_belongs_to_the_pane_clicked_last() {
    let dir = fixture("one-path-bar");
    let (deep, sub) = (dir.join("sub/deep"), dir.join("sub"));
    fs::create_dir_all(&deep).unwrap();
    let crumb = |path: &std::path::Path| format!("crumb-{}", path.components().count() - 1);
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.send(Msg::Activate(1, Box::new(Msg::Go(sub.clone()))));
    wait_for(&mut h, "listed", |app| app.tabs.iter().all(|t| !t.loading));
    h.settle();
    h.rect(crumb(&sub).as_str()).unwrap();
    for bar in ["t0-pane-bar", "t1-pane-bar", "t0-breadcrumbs", "t1-breadcrumbs"] {
        h.rect(bar).unwrap_err();
    }

    h.click("t0-files-pane").unwrap();
    h.settle();
    assert_eq!(h.app().active, 0);
    h.rect(crumb(&dir).as_str()).unwrap();
    h.rect(crumb(&sub).as_str()).unwrap_err();
    h.click("view-as-grid").unwrap();
    h.settle();
    assert_eq!(h.app().tabs[0].mode, crate::tab::ViewMode::Grid);
    assert_eq!(h.app().tabs[1].mode, crate::tab::ViewMode::List);

    h.click("t1-files-pane").unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    h.click("back").unwrap();
    wait_for(&mut h, "back", |app| !app.tab().loading);
    assert_eq!(h.app().tabs[1].current, dir);
    assert_eq!(h.app().tabs[0].current, dir);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
