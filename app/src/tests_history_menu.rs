use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    history_menu::Direction,
    menu::Action,
    model::Msg,
    search::Collection,
    tests::{fixture, harness, wait_for},
};

#[test]
fn the_back_button_menu_lists_the_folders_behind_and_jumps_several_steps() {
    let dir = fixture("history-menu");
    let deep = dir.join("sub").join("deep");
    fs::create_dir_all(deep.join("deeper")).unwrap();
    let mut h = harness(&dir);
    for path in [dir.join("sub"), deep.clone(), deep.join("deeper")] {
        h.send(Msg::Go(path));
        wait_for(&mut h, "listed", |app| !app.tab().loading);
    }
    h.rect("forward").unwrap();
    h.context_click("forward").unwrap();
    h.settle();
    assert!(h.app().menu.is_none(), "nothing ahead, no menu");

    h.context_click("back").unwrap();
    h.settle();
    let menu = h.app().menu.as_ref().expect("history menu");
    assert_eq!(
        menu.actions,
        [1, 2, 3].map(|steps| Action::History(Direction::Back, steps))
    );
    assert_eq!(h.text("context-menu-item-0-label").as_deref(), Some("deep"));
    assert_eq!(h.text("context-menu-item-1-label").as_deref(), Some("sub"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::MenuPick(2));
    wait_for(&mut h, "went back", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, dir);
    assert!(h.app().tab().back.is_empty());

    h.context_click("forward").unwrap();
    h.settle();
    assert_eq!(h.text("context-menu-item-0-label").as_deref(), Some("sub"));
    assert_eq!(h.text("context-menu-item-2-label").as_deref(), Some("deeper"));
    h.send(Msg::MenuPick(1));
    wait_for(&mut h, "went forward", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, deep);
    assert_eq!(h.app().tab().back, [dir.clone(), dir.join("sub")]);
    assert_eq!(h.app().tab().forward, [deep.join("deeper")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_middle_click_on_back_forward_and_up_opens_a_background_tab() {
    let dir = fixture("history-middle");
    let sub = dir.join("sub");
    let mut h = harness(&dir);
    h.send(Msg::Go(sub.clone()));
    wait_for(&mut h, "listed", |app| !app.tab().loading);
    for (count, button) in [(2, "back"), (3, "up")] {
        h.middle_click(button).unwrap();
        wait_for(&mut h, "a background tab", |app| {
            app.tabs.len() == count && app.tabs.iter().all(|t| !t.loading)
        });
        assert_eq!(h.app().active, 0, "{button}");
        assert_eq!(h.app().tab().current, sub, "{button}");
        assert_eq!(h.app().tabs[1].current, dir, "{button}");
    }
    h.send(Msg::Back);
    wait_for(&mut h, "went back", |app| !app.tab().loading);
    h.middle_click("forward").unwrap();
    wait_for(&mut h, "a tab ahead", |app| {
        app.tabs.len() == 4 && app.tabs.iter().all(|t| !t.loading)
    });
    assert_eq!(h.app().tabs[1].current, sub);
    assert_eq!(h.app().tab().current, dir);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_middle_click_on_up_in_the_second_pane_opens_the_tab_beside_that_pane() {
    let dir = fixture("history-middle-pane");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.send(Msg::Activate(1, Box::new(Msg::Go(dir.join("sub")))));
    wait_for(&mut h, "listed", |app| app.tabs.iter().all(|t| !t.loading));
    h.middle_click("up").unwrap();
    wait_for(&mut h, "a background tab", |app| {
        app.tabs.len() == 3 && app.tabs.iter().all(|t| !t.loading)
    });
    assert_eq!(h.app().active, 1);
    assert_eq!(h.app().tabs[1].current, dir.join("sub"));
    assert_eq!(h.app().tabs[2].current, dir);
    assert_eq!(h.app().split, Some([0, 1]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_back_menu_acts_on_the_active_pane() {
    let dir = fixture("history-pane");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    wait_for(&mut h, "split", |app| {
        app.tabs.len() == 2 && !app.tabs.iter().any(|t| t.loading)
    });
    h.send(Msg::Activate(1, Box::new(Msg::Go(dir.join("sub")))));
    wait_for(&mut h, "listed", |app| !app.tab().loading);
    h.settle();
    h.context_click("back").unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    h.send(Msg::MenuPick(0));
    wait_for(&mut h, "went back", |app| !app.tab().loading);
    assert_eq!(h.app().tabs[1].current, h.app().tabs[0].current);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_mouse_side_buttons_go_back_and_forward_in_the_pane_under_the_pointer() {
    use zelazo::app::PointerButton;
    let dir = crate::tests::fixture("side-buttons");
    let mut h = crate::tests::harness(&dir);
    h.send(Msg::Go(dir.join("sub")));
    crate::tests::wait_for(&mut h, "sub", |app| {
        !app.tab().loading && app.tab().current == dir.join("sub")
    });
    h.nav_click("t0-files-pane", PointerButton::Back).unwrap();
    crate::tests::wait_for(&mut h, "back", |app| app.tab().current == dir);
    h.nav_click("t0-files-pane", PointerButton::Forward).unwrap();
    crate::tests::wait_for(&mut h, "forward", |app| app.tab().current == dir.join("sub"));

    h.send(Msg::ToggleSplit);
    h.settle();
    let [left, right] = h.app().split.unwrap();
    h.send(Msg::Activate(right, Box::new(Msg::Go(dir.clone()))));
    h.send(Msg::Activate(left, Box::new(Msg::Refresh)));
    crate::tests::wait_for(&mut h, "both panes listed", |app| app.tabs.iter().all(|t| !t.loading));
    assert_eq!(h.app().active, left);
    h.nav_click(format!("t{right}-files-pane").as_str(), PointerButton::Back)
        .unwrap();
    crate::tests::wait_for(&mut h, "the right pane back", |app| app.tabs[right].current != dir);
    assert_eq!(
        h.app().active,
        right,
        "the pane under the pointer became the active one"
    );
    assert_eq!(h.app().tabs[left].current, dir.join("sub"), "the other pane stayed");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recent_and_starred_are_places_back_and_forward_return_to() {
    let dir = fixture("history-lists");
    let mut h = harness(&dir);
    h.send(Msg::StarPath(dir.join("a.txt"), true));
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    h.send(Msg::ShowStarred);
    wait_for(&mut h, "starred listed", |app| app.tab().len() == 1);
    h.send(Msg::ShowRecent);
    h.settle();
    assert_eq!(h.app().collection(), Some(Collection::Recent));
    h.send(Msg::Back);
    wait_for(&mut h, "starred again", |app| {
        app.collection() == Some(Collection::Starred) && app.tab().len() == 1
    });
    h.send(Msg::Back);
    wait_for(&mut h, "the folder it was opened from", |app| !app.tab().loading);
    assert_eq!((h.app().collection(), &h.app().tab().current), (None, &dir.join("sub")));
    h.send(Msg::Back);
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.send(Msg::Forward);
    h.send(Msg::Forward);
    wait_for(&mut h, "starred once more", |app| {
        app.collection() == Some(Collection::Starred)
    });
    // a folder opened from the list, also the one behind it, leads back to the list
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    h.send(Msg::Back);
    h.settle();
    assert_eq!(h.app().collection(), Some(Collection::Starred));
    assert!(!h.app().tab().can_go_up());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!((h.app().collection(), &h.app().tab().current), (None, &dir.join("sub")));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn back_leaves_a_search_and_stays_in_its_folder() {
    let dir = fixture("history-search");
    let mut h = harness(&dir);
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("x".to_owned()));
    h.settle();
    h.send(Msg::Back);
    h.settle();
    assert!(h.app().tab().search.is_none());
    assert_eq!(h.app().tab().current, dir.join("sub"));
    fs::remove_dir_all(&dir).unwrap();
}
