use std::fs;

use zelazo::app::WindowPlacement;

use crate::{
    model::Msg,
    tests::{fixture, harness, harness_with},
};

#[test]
fn the_tabs_of_the_last_session_reopen_at_start_when_the_setting_is_on() {
    let dir = fixture("session");
    fs::create_dir(dir.join("gone")).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::OpenSettings);
    h.click("set-pages-tab-2").unwrap();
    h.click("set-restore-tabs").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::CloseSettings);
    assert!(crate::settings::load().restore_tabs);
    h.send(Msg::NewTab);
    h.send(Msg::Go(dir.join("gone")));
    h.send(Msg::NewTab);
    h.send(Msg::Go(dir.join("sub")));
    h.send(Msg::SelectTab(0));
    h.send(Msg::ToggleSplit);
    h.settle();
    let split = h.app().split;
    h.send(Msg::WindowTick);
    h.settle();
    let saved = crate::settings::load();
    assert_eq!(saved.session_tabs.len(), 4, "{:?}", saved.session_tabs);
    assert_eq!(saved.session_split, split);
    drop(h);

    fs::remove_dir(dir.join("gone")).unwrap();
    let mut h = harness_with(&dir, |app| app.behavior.restore_tabs = true);
    h.send(Msg::RestoreSession);
    h.settle();
    let tabs: Vec<_> = h.app().tabs.iter().map(|t| t.current.clone()).collect();
    assert_eq!(
        tabs,
        [dir.clone(), dir.clone(), dir.join("sub")],
        "a missing folder is left out"
    );
    assert_eq!(h.app().active, 0);
    assert_eq!(h.app().split, Some([0, 1]));
    assert!(
        h.app().tabs.iter().all(|t| !t.loading && t.error.is_none()),
        "every tab is listed"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SetRestoreTabs(false));
    assert!(
        crate::settings::load().session_tabs.is_empty(),
        "turning it off forgets the tabs"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_the_setting_the_start_loads_only_the_named_folder() {
    let dir = fixture("session-off");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::WindowTick);
    h.settle();
    assert!(crate::settings::load().session_tabs.is_empty());
    h.send(Msg::RestoreSession);
    h.settle();
    assert_eq!(h.app().tabs.len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_next_window_opens_where_the_last_one_was_closed() {
    let dir = fixture("window-placement");
    let closed = WindowPlacement {
        width: 900,
        height: 640,
        position: Some((-20, 40)),
        maximized: true,
    };
    let mut h = harness(&dir);
    assert_ne!(h.app().saved_window, closed);
    h.runtime_mut().set_window_placement(closed);
    h.runtime_mut().close();
    drop(h);
    assert_eq!(harness(&dir).app().saved_window, closed);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_window_too_small_to_use_keeps_the_size_of_the_last_one() {
    let dir = fixture("window-tiny");
    let mut h = harness(&dir);
    let before = h.app().saved_window;
    h.runtime_mut().set_window_placement(WindowPlacement {
        width: 20,
        height: 10,
        position: None,
        maximized: false,
    });
    h.runtime_mut().close();
    drop(h);
    assert_eq!(harness(&dir).app().saved_window, before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_closing_window_saves_the_tabs_opened_since_the_last_timer() {
    let dir = fixture("session-close");
    let mut h = harness_with(&dir, |app| app.behavior.restore_tabs = true);
    h.send(Msg::NewTab);
    h.runtime_mut().close();
    assert_eq!(crate::settings::load().session_tabs.len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}
