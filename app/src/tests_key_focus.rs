//! The Tab key and what the focused control hears.

use std::fs;

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    model::FileManager,
    tests::{fixture, harness},
};

fn focused(h: &mut Harness<FileManager>) -> String {
    let tree = h.tree().unwrap();
    tree.nodes
        .iter()
        .find(|n| n.focused)
        .map_or_else(String::new, |n| n.key.to_string())
}

fn press(h: &mut Harness<FileManager>, key: Key) {
    h.press_key(key, Modifiers::NONE).unwrap();
    h.settle();
}

/// Every stop of the Tab key, once around the window.
fn stops(h: &mut Harness<FileManager>) -> Vec<String> {
    let mut stops = Vec::new();
    loop {
        press(h, Key::Tab);
        let stop = focused(h);
        if stops.first() == Some(&stop) {
            return stops;
        }
        assert!(stops.len() < 100, "no way around: {stops:?}");
        stops.push(stop);
    }
}

fn tab_to(h: &mut Harness<FileManager>, key: &str) {
    for _ in 0..100 {
        if focused(h) == key {
            return;
        }
        press(h, Key::Tab);
    }
    panic!("Tab never comes to {key}");
}

#[test]
fn tab_stops_at_controls_and_once_at_the_files() {
    let dir = fixture("focus-stops");
    let mut h = harness(&dir);
    for view in ["view-as-list", "view-as-grid", "view-as-compact"] {
        h.click(view).unwrap();
        h.settle();
        let stops = stops(&mut h);
        for key in ["home", "settings", "sidebar-modes-0", "place-0", "t0-files-pane"] {
            assert!(stops.iter().any(|stop| stop == key), "{view}: {key} not in {stops:?}");
        }
        let idle = |stop: &&String| {
            stop.contains("-row-") || stop.contains("-cell-") || stop.ends_with("-anchor") || stop.ends_with("-divider")
        };
        assert_eq!(stops.iter().find(idle), None, "{view}: {stops:?}");
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn enter_and_space_press_the_control_reached_with_tab_and_an_arrow_goes_back_to_the_files() {
    let dir = fixture("focus-press");
    let mut h = harness(&dir);
    press(&mut h, Key::Down);
    let selected = h.app().tab().selected.len();
    assert_eq!(selected, 1);

    tab_to(&mut h, "view-as-grid");
    press(&mut h, Key::Enter);
    assert!(h.app().tab().mode.is_cells(), "Enter pressed the button");
    assert_eq!(h.app().tab().current, dir, "and opened nothing");
    tab_to(&mut h, "view-as-list");
    press(&mut h, Key::Space);
    assert!(!h.app().tab().mode.is_cells());
    assert!(h.app().preview.is_none());

    press(&mut h, Key::Down);
    assert_eq!(focused(&mut h), "t0-files-pane");
    press(&mut h, Key::Space);
    assert!(h.app().preview.is_some(), "Space is for the files again");
    press(&mut h, Key::Escape);
    h.rect("t0-files-ring")
        .expect("the files show that they have the focus");
    h.click("t0-row-1").unwrap();
    h.settle();
    assert!(
        h.app().tab().selected.contains(&h.app().tab().entry(1).unwrap().path),
        "a click goes through the ring"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_press_on_a_file_closes_a_list_or_a_menu_that_has_the_focus() {
    let dir = fixture("focus-popup");
    let mut h = harness(&dir);
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    assert!(h.app().tab().editing_path);
    h.click("t0-row-1").unwrap();
    h.settle();
    assert_eq!(focused(&mut h), "t0-files-pane");
    h.click("menubar-0").unwrap();
    press(&mut h, Key::Down);
    assert!(focused(&mut h).starts_with("menubar-0-menu-item-"));
    h.click("t0-row-1").unwrap();
    h.settle();
    assert_eq!(h.app().menu_bar_state.open, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_clicked_button_leaves_the_keys_to_the_files() {
    let dir = fixture("focus-click");
    let mut h = harness(&dir);
    h.click("t0-row-0").unwrap();
    h.click("view-as-compact").unwrap();
    h.settle();
    press(&mut h, Key::Space);
    assert!(h.app().preview.is_some());
    assert!(h.app().tab().mode.is_cells());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_list_of_a_search_filter_is_used_with_the_keys_and_closed_before_the_search() {
    let dir = fixture("focus-filter");
    let mut h = harness(&dir);
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    h.settle();
    h.type_text("t0-search", "nothing-like-it").unwrap();
    h.settle();
    h.click("t0-search-size-trigger").unwrap();
    h.settle();
    let size = |h: &Harness<FileManager>| h.app().tab().search.as_ref().map(|search| search.size_menu);
    assert!(size(&h).unwrap().open);
    press(&mut h, Key::Escape);
    assert!(!size(&h).expect("the search goes on").open);
    h.click("t0-search-size-trigger").unwrap();
    h.settle();
    press(&mut h, Key::Down);
    assert_eq!(size(&h).unwrap().selected, Some(1));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn delete_and_rename_with_a_control_focused_leave_the_files_alone() {
    let dir = fixture("focus-delete");
    let mut h = harness(&dir);
    press(&mut h, Key::Down);
    let listed = h.app().tab().len();
    tab_to(&mut h, "place-0");
    press(&mut h, Key::Delete);
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    press(&mut h, Key::F(2));
    assert!(h.app().dialog.is_none());
    assert_eq!(h.app().tab().len(), listed);
    assert_eq!(h.app().tab().selected.len(), 1);

    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(focused(&mut h), "t0-files-pane");
    assert_eq!(h.app().tab().selected.len(), listed);
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    assert!(h.app().dialog.is_some(), "the files hear it again");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn alt_and_a_letter_or_f10_open_a_menu_of_the_bar() {
    let dir = fixture("focus-alt");
    let mut h = harness(&dir);
    h.press_key(Key::Char('v'), Modifiers::ALT).unwrap();
    h.settle();
    assert_eq!(h.app().menu_bar_state.open, Some(2));
    assert_eq!(focused(&mut h), "menubar-2-menu-item-0");
    press(&mut h, Key::Right);
    assert_eq!(h.app().menu_bar_state.open, Some(3));
    press(&mut h, Key::Escape);
    assert_eq!(h.app().menu_bar_state.open, None);

    press(&mut h, Key::F(10));
    assert_eq!(h.app().menu_bar_state.open, Some(0));
    press(&mut h, Key::Down);
    let tabs = h.app().tabs.len();
    assert_eq!(focused(&mut h), "menubar-0-menu-item-1");
    press(&mut h, Key::Enter);
    assert_eq!(h.app().tabs.len(), tabs + 1, "New tab is the second entry");
    assert_eq!(h.app().menu_bar_state.open, None);

    h.context_click("t1-row-0").unwrap();
    for item in [0, 1, 2] {
        press(&mut h, Key::Down);
        assert_eq!(focused(&mut h), format!("context-menu-item-{item}"));
    }
    press(&mut h, Key::Up);
    assert_eq!(focused(&mut h), "context-menu-item-1");
    let mut group = focused(&mut h);
    while h.rect(format!("{group}-chevron").as_str()).is_err() {
        press(&mut h, Key::Down);
        group = focused(&mut h);
    }
    press(&mut h, Key::Right);
    assert_eq!(focused(&mut h), format!("{group}-0"));
    press(&mut h, Key::Escape);
    assert_eq!(focused(&mut h), group, "back in the menu");
    assert!(h.app().menu.is_some());
    press(&mut h, Key::Escape);
    assert!(h.app().menu.is_none());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
