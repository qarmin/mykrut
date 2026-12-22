use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    menu_bar_ui::Command,
    model::Msg,
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
};

#[test]
fn ctrl_shift_t_reopens_the_closed_tab_in_its_place_with_its_history() {
    let dir = fixture("reopen-tab");
    let mut h = harness(&dir);
    assert!(Command::ReopenTab.item(h.app()).disabled);
    h.send(Msg::NewTab);
    h.send(Msg::Go(dir.join("sub")));
    h.send(Msg::ToggleView);
    wait_for(&mut h, "sub listed", |app| !app.tab().loading);
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().tabs.len(), 3);
    h.send(Msg::CloseTab(1));
    h.settle();
    assert_eq!(h.app().tabs.len(), 2);
    assert!(!Command::ReopenTab.item(h.app()).disabled);
    h.press_key(
        Key::Char('t'),
        Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        },
    )
    .unwrap();
    wait_for(&mut h, "reopened tab listed", |app| !app.tab().loading);
    assert_eq!(h.app().tabs.len(), 3);
    assert_eq!(h.app().active, 1);
    let tab = h.app().tab();
    assert_eq!(tab.current, dir.join("sub"));
    assert_eq!(tab.back, vec![dir.clone()]);
    assert_eq!(tab.mode, ViewMode::Grid);
    assert!(h.app().closed_tabs.is_empty());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::ReopenTab);
    h.settle();
    assert_eq!(h.app().tabs.len(), 3, "nothing left to reopen");
    fs::remove_dir_all(&dir).unwrap();
}
