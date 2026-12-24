use std::fs;

use zelazo::test::Selector;

use crate::{
    menu::Action,
    model::Msg,
    tests::{fixture, wait_for},
    tests_tree::tree_harness,
};

fn pick(h: &mut zelazo::test::Harness<crate::model::FileManager>, row: usize, action: Action) {
    h.context_click(format!("side-tree-row-{row}").as_str()).unwrap();
    h.settle();
    let menu = h.app().menu.clone().expect("the row menu opened");
    assert!(menu.folder.is_some());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let at = menu.actions.iter().position(|a| *a == action).unwrap();
    h.send(Msg::MenuPick(at));
    h.settle();
}

#[test]
fn the_menu_of_a_tree_row_acts_on_its_folder() {
    let dir = fixture("side-tree-menu");
    fs::create_dir_all(dir.join("alpha")).unwrap();
    fs::create_dir_all(dir.join("beta")).unwrap();
    let mut h = tree_harness(&dir);
    assert_eq!(h.app().side_tree.path_of(2), Some(dir.join("beta").as_path()));

    pick(&mut h, 2, Action::Properties);
    let title = h.app().properties.as_ref().map(|p| p.title.clone());
    assert_eq!(title.as_deref(), Some("beta"));
    h.send(Msg::CloseProperties);

    pick(&mut h, 1, Action::NewTab);
    wait_for(&mut h, "alpha in a new tab", |app| {
        app.tabs.len() == 2 && app.tab().current == dir.join("alpha")
    });

    pick(&mut h, 2, Action::Open);
    wait_for(&mut h, "beta opened", |app| app.tab().current == dir.join("beta"));
    assert_eq!(h.app().tabs.len(), 2);

    pick(&mut h, 1, Action::Star);
    assert!(h.app().starred.contains(&dir.join("alpha")));
    h.context_click("side-tree-row-1").unwrap();
    h.settle();
    let at = h
        .app()
        .menu
        .as_ref()
        .unwrap()
        .actions
        .iter()
        .position(|a| *a == Action::Star)
        .unwrap();
    assert_eq!(
        h.text(format!("context-menu-item-{at}-label").as_str()).unwrap(),
        "Unstar"
    );
    h.send(Msg::MenuPick(at));
    h.settle();
    assert!(!h.app().starred.contains(&dir.join("alpha")));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_dropped_on_a_tree_row_move_into_its_folder_and_resting_does_not_expand_it() {
    let dir = fixture("side-tree-drop");
    fs::create_dir_all(dir.join("target/inner")).unwrap();
    fs::write(dir.join("a.txt"), b"x").unwrap();
    let mut h = tree_harness(&dir);
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "a.txt"))
        .unwrap();
    let key = format!("t0-row-{row}");
    h.click(key.as_str()).unwrap();
    h.settle();
    let from = h.rect(key.as_str()).unwrap();
    let target = h.app().side_tree.row_of(&dir.join("target")).unwrap();
    let spot = h.rect(format!("side-tree-row-{target}").as_str()).unwrap();
    let onto = (spot.x + spot.width / 2.0, spot.y + spot.height / 2.0);
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(onto.0, onto.1).unwrap();
    h.settle();
    assert_eq!(h.app().drop_place.as_deref(), Some(dir.join("target").as_path()));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.advance(1_000);
    h.settle();
    assert_eq!(h.app().side_tree.row_of(&dir.join("target/inner")), None);
    h.release(Selector::Point(onto.0, onto.1)).unwrap();
    wait_for(&mut h, "moved", |app| {
        app.transfers.is_empty() && dir.join("target/a.txt").exists()
    });
    assert!(!dir.join("a.txt").exists());
    assert_eq!(h.app().drop_place, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_breadcrumb_has_the_folder_menu_and_a_middle_click_opens_a_background_tab() {
    // a short name: with a process id of seven digits a longer one gives way to `...`
    let dir = fixture("crumb");
    fs::create_dir_all(dir.join("inner")).unwrap();
    let mut h = crate::tests::harness(&dir.join("inner"));
    let crumbs = dir.join("inner").components().count();
    let parent = format!("crumb-{}", crumbs - 2);
    h.context_click(parent.as_str()).unwrap();
    h.settle();
    let menu = h.app().menu.clone().expect("the crumb menu opened");
    assert_eq!(menu.folder.as_deref(), Some(dir.as_path()));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let at = menu.actions.iter().position(|a| *a == Action::Open).unwrap();
    h.send(Msg::MenuPick(at));
    wait_for(&mut h, "parent listed", |app| {
        app.tab().current == dir && !app.tab().loading
    });

    let inner = format!("crumb-{}", crumbs - 2);
    h.send(Msg::Go(dir.join("inner")));
    wait_for(&mut h, "inner listed", |app| !app.tab().loading);
    h.middle_click(inner.as_str()).unwrap();
    wait_for(&mut h, "background tab", |app| app.tabs.len() == 2);
    assert_eq!(h.app().active, 0);
    assert_eq!(h.app().tabs.get(1).map(|t| t.current.clone()), Some(dir.clone()));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_tree_row_with_an_open_menu_is_outlined() {
    let dir = fixture("side-tree-menu-mark");
    fs::create_dir_all(dir.join("alpha")).unwrap();
    let mut h = tree_harness(&dir);
    h.context_click("side-tree-row-1").unwrap();
    h.settle();
    let border = |h: &mut zelazo::test::Harness<crate::model::FileManager>, key: &str| {
        let tree = h.tree_painted().unwrap();
        tree.nodes
            .iter()
            .find(|n| n.key.as_str() == key)
            .and_then(|n| n.paint.as_ref().and_then(|p| p.border.clone()))
    };
    assert!(
        border(&mut h, "side-tree-drop-1").is_some(),
        "the menu's row is outlined"
    );
    assert!(border(&mut h, "side-tree-drop-0").is_none());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.key(zelazo::app::Key::Escape).unwrap();
    h.settle();
    assert!(h.app().menu.is_none());
    h.rect("side-tree-drop").unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_of_the_tree_is_cut_and_trashed_but_not_the_one_that_holds_home() {
    let dir = fixture("side-tree-take");
    fs::create_dir_all(dir.join("alpha")).unwrap();
    fs::create_dir_all(dir.join("beta")).unwrap();
    let mut h = tree_harness(&dir);
    pick(&mut h, 1, Action::Cut);
    assert!(h.app().clipboard.is_cut(&dir.join("alpha")));
    pick(&mut h, 1, Action::Copy);
    assert!(h.app().clipboard.is_some() && !h.app().clipboard.is_cut(&dir.join("alpha")));
    pick(&mut h, 2, Action::Trash);
    wait_for(&mut h, "beta gone", |_| !dir.join("beta").exists());
    assert!(dir.join("alpha").exists());
    let home = dirs::home_dir().unwrap();
    h.send(Msg::CrumbMenu(50.0, 50.0, home));
    assert!(!h.app().menu.as_ref().unwrap().actions.contains(&Action::Trash));
    fs::remove_dir_all(&dir).unwrap();
}
