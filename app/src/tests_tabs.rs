use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    command::Command,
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

#[test]
fn a_middle_click_on_a_folder_opens_it_in_a_background_tab() {
    let dir = fixture("middle-tab");
    let mut h = harness(&dir);
    let row = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        h.app().tab().entries().position(|e| e.name() == name).unwrap()
    };
    let file = row(&h, "a.txt");
    h.middle_click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 1, "a file opens no tab");
    let folder = row(&h, "sub");
    h.middle_click(format!("t0-row-{folder}").as_str()).unwrap();
    wait_for(&mut h, "background tab listed", |app| {
        app.tabs.get(1).is_some_and(|t| !t.loading)
    });
    assert_eq!(h.app().active, 0, "the current tab stays in front");
    assert_eq!(h.app().tabs[1].current, dir.join("sub"));
    assert_eq!(h.app().tab().current, dir);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.middle_click("place-0").unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 3);
    assert_eq!(h.app().active, 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tab_keys_of_other_file_managers_switch_and_move_tabs_and_f9_hides_the_sidebar() {
    let dir = fixture("tab-keys");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().active, 2);
    h.press_key(Key::PageDown, Modifiers::CTRL).unwrap();
    assert_eq!(h.app().active, 0, "Ctrl+PageDown wraps to the first tab");
    h.press_key(Key::PageUp, Modifiers::CTRL).unwrap();
    assert_eq!(h.app().active, 2);
    let id = h.app().tab().id;
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };
    h.press_key(Key::PageUp, ctrl_shift).unwrap();
    assert_eq!(h.app().active, 1, "Ctrl+Shift+PageUp moves the tab left");
    assert_eq!(h.app().tab().id, id);
    h.press_key(Key::Char('1'), Modifiers::ALT).unwrap();
    assert_eq!(h.app().active, 0);

    h.rect("place-0").unwrap();
    h.press_key(Key::F(9), Modifiers::NONE).unwrap();
    h.settle();
    h.rect("place-0").unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::F(9), Modifiers::NONE).unwrap();
    h.settle();
    h.rect("place-0").unwrap();

    h.press_key(Key::Char('q'), Modifiers::CTRL).unwrap();
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_tab_label_closes_on_a_middle_click_and_its_menu_closes_the_others() {
    let dir = fixture("tab-menu");
    let mut h = harness(&dir);
    for _ in 0..3 {
        h.send(Msg::NewTab);
    }
    h.send(Msg::Go(dir.join("sub")));
    wait_for(&mut h, "four tabs", |app| app.tabs.len() == 4 && !app.tab().loading);
    h.middle_click("tab-0").unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 3);

    h.context_click("tab-1").unwrap();
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    let others = actions
        .iter()
        .position(|a| *a == crate::menu::Action::Tab(crate::tab_menu::TabCommand::CloseOthers, 1))
        .unwrap();
    assert_eq!(h.text("context-menu-item-0-label").as_deref(), Some("New tab"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::MenuPick(others));
    h.settle();
    assert_eq!(h.app().tabs.len(), 1);
    assert_eq!(h.app().active, 0);
    h.rect("tab-strip").unwrap_err();

    h.send(Msg::ReopenTab);
    h.settle();
    assert_eq!(h.app().tabs.len(), 2, "closed tabs can be reopened");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_enter_opens_the_folder_in_a_tab_alt_down_enters_it_and_ctrl_shift_c_copies_the_path() {
    let dir = fixture("open-keys");
    let mut h = harness(&dir);
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };
    h.press_key(Key::Char('c'), ctrl_shift).unwrap();
    h.settle();
    assert_eq!(
        h.clipboard().as_deref(),
        Some(dir.to_str().unwrap()),
        "nothing selected: the folder"
    );
    let row = h.app().tab().entries().position(|e| e.name() == "sub").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.press_key(Key::Char('c'), ctrl_shift).unwrap();
    h.settle();
    assert_eq!(h.clipboard().as_deref(), Some(dir.join("sub").to_str().unwrap()));
    assert_eq!(
        Command::CopyPath.item(h.app()).shortcut.as_deref(),
        Some("Ctrl+Shift+C")
    );

    h.press_key(Key::Enter, Modifiers::CTRL).unwrap();
    wait_for(&mut h, "new tab listed", |app| {
        app.tabs.len() == 2 && !app.tab().loading
    });
    assert_eq!(h.app().tab().current, dir.join("sub"));
    h.send(Msg::SelectTab(0));
    h.settle();
    h.press_key(Key::Down, Modifiers::ALT).unwrap();
    wait_for(&mut h, "entered", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, dir.join("sub"));
    assert_eq!(h.app().tabs.len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_plus_at_the_end_of_the_tab_strip_opens_a_new_tab() {
    let dir = fixture("tab-plus");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().tabs.len(), 2);
    h.click(crate::tab_strip::NEW_TAB_BUTTON).unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 3);
    assert_eq!(h.app().active, 2, "the new tab is the active one");
    let strip = h.rect("tab-strip").unwrap();
    let plus = h.rect(crate::tab_strip::NEW_TAB_BUTTON).unwrap();
    let last = h.rect("tab-2").unwrap();
    assert!(plus.x >= last.x + last.width, "after the last tab");
    assert!(plus.x + plus.width <= strip.x + strip.width + 0.5);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_active_tab_and_the_one_under_the_pointer_show_a_close_button() {
    let dir = fixture("tab-close-hover");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.settle();
    let shown = |h: &mut zelazo::test::Harness<crate::model::FileManager>, tab: usize| {
        h.rect(format!("tab-{tab}-close-icon").as_str()).is_ok()
    };
    h.hover("place-0").unwrap();
    h.settle();
    assert_eq!([0, 1, 2].map(|i| shown(&mut h, i)), [false, false, true]);
    h.hover("tab-0").unwrap();
    h.settle();
    assert_eq!([0, 1, 2].map(|i| shown(&mut h, i)), [true, false, true]);
    h.click("tab-0-close").unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 2);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_a_split_view_takes_the_tab_made_for_it_and_keeps_the_active_pane() {
    let dir = fixture("split-tabs");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.rect("tab-strip").unwrap_err();
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!((h.app().tabs.len(), h.app().split), (1, None));

    h.send(Msg::ToggleSplit);
    h.send(Msg::Activate(1, Box::new(Msg::Go(dir.join("sub")))));
    wait_for(&mut h, "sub listed", |app| !app.tab().loading);
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!(h.app().tabs.len(), 1);
    assert_eq!(h.app().tab().current, dir.join("sub"), "the active pane stays");
    h.send(Msg::ReopenTab);
    h.settle();
    assert_eq!(h.app().tab().current, dir, "the other one can be reopened");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_split_view_of_two_older_tabs_leaves_both_when_it_closes() {
    let dir = fixture("split-old-tabs");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::ToggleSplit);
    assert_eq!(h.app().split, Some([1, 2]));
    h.send(Msg::Activate(2, Box::new(Msg::SelectTab(0))));
    assert_eq!(h.app().split, Some([1, 0]));
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!((h.app().tabs.len(), h.app().split), (3, None));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tabs_opened_and_closed_in_a_split_view_keep_the_panes() {
    let dir = fixture("split-new-tab");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let ids = |h: &zelazo::test::Harness<crate::model::FileManager>| {
        h.app().split.map(|pair| pair.map(|i| h.app().tabs[i].id))
    };
    let [left, right] = ids(&h).unwrap();
    h.send(Msg::NewTab);
    h.settle();
    let new = h.app().tab().id;
    assert_eq!(ids(&h), Some([new, right]), "the new tab is in the active pane");
    h.rect("tab-strip").unwrap();
    let old = h.app().tabs.iter().position(|t| t.id == left).unwrap();
    h.send(Msg::CloseTab(old));
    h.settle();
    assert_eq!(ids(&h), Some([new, right]));
    assert_eq!(h.app().tab().id, new);
    h.send(Msg::ReopenTab);
    h.settle();
    assert_eq!(ids(&h).unwrap()[1], right);
    assert_eq!(h.app().tabs.len(), 3);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn switching_tabs_in_a_split_view_goes_through_the_tabs_of_no_pane() {
    let dir = fixture("split-cycle");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.send(Msg::SelectTab(0));
    h.settle();
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!(
        (h.app().split, h.app().active, h.app().tabs.len()),
        (Some([0, 1]), 0, 4)
    );
    let mut seen = Vec::new();
    for _ in 0..3 {
        h.press_key(Key::Tab, Modifiers::CTRL).unwrap();
        h.settle();
        seen.push(h.app().active);
        assert_eq!(h.app().split, Some([h.app().active, 1]), "the other pane stays");
    }
    assert_eq!(seen, [2, 3, 0]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_the_tab_of_a_pane_leaves_the_other_pane() {
    let dir = fixture("split-close-pane");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.settle();
    h.send(Msg::ToggleSplit);
    h.settle();
    let [left, right] = h.app().split.unwrap();
    let kept = h.app().tabs[left].id;
    // the right pane shows a tab with a stranger beside it in the strip
    h.send(Msg::Activate(right, Box::new(Msg::SelectTab(0))));
    assert_eq!(h.app().split, Some([left, 0]));
    h.send(Msg::CloseTab(0));
    h.settle();
    assert_eq!((h.app().split, h.app().tab().id), (None, kept));

    h.send(Msg::ToggleSplit);
    h.settle();
    let [left, right] = h.app().split.unwrap();
    let kept = h.app().tabs[right].id;
    h.send(Msg::Activate(left, Box::new(Msg::Nop)));
    h.send(Msg::CloseTab(left));
    h.settle();
    assert_eq!((h.app().split, h.app().tab().id), (None, kept));
    let _ = std::fs::remove_dir_all(&dir);
}
