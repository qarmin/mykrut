use std::fs;

use zelazo::app::Modifiers;

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, harness_with},
};

type H = zelazo::test::Harness<FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap()
}

fn names(h: &H) -> Vec<String> {
    h.app().tab().entries().map(|e| e.name().to_owned()).collect()
}

fn single_click(app: &mut FileManager) {
    app.behavior.single_click = true;
}

#[test]
fn a_single_click_opens_a_folder_when_the_setting_is_on() {
    let dir = fixture("single-click");
    let mut h = harness_with(&dir, single_click);
    let sub = row_of(&h, "sub");
    h.click(format!("t0-row-{sub}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_single_click_only_selects_by_default() {
    let dir = fixture("single-click-off");
    let mut h = harness(&dir);
    let sub = row_of(&h, "sub");
    h.click(format!("t0-row-{sub}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    assert!(h.app().tab().selected.contains(&dir.join("sub")));
    h.double_click(format!("t0-row-{sub}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_and_shift_clicks_select_without_opening_in_single_click_mode() {
    let dir = fixture("single-click-mods");
    let mut h = harness_with(&dir, single_click);
    let sub = row_of(&h, "sub");
    h.click_with(format!("t0-row-{sub}").as_str(), Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    assert!(h.app().tab().selected.contains(&dir.join("sub")));
    h.click_with(format!("t0-row-{sub}").as_str(), Modifiers::SHIFT)
        .unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_folder_in_single_click_mode_moves_it_instead_of_opening_it() {
    let dir = fixture("single-click-drag");
    fs::create_dir_all(dir.join("zz-dest")).unwrap();
    let mut h = harness_with(&dir, single_click);
    let (sub, dest) = (row_of(&h, "sub"), row_of(&h, "zz-dest"));
    h.click_with(format!("t0-row-{sub}").as_str(), Modifiers::CTRL).unwrap();
    h.settle();
    h.drag(format!("t0-row-{sub}").as_str(), format!("t0-row-{dest}").as_str())
        .unwrap();
    crate::tests::wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dir.join("zz-dest/sub").exists()
    });
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn folders_mix_with_files_when_the_setting_is_off_and_it_is_saved() {
    let dir = fixture("folders-first");
    fs::write(dir.join("zz.txt"), b"z").unwrap();
    let mut h = harness(&dir);
    assert_eq!(names(&h), ["sub", "a.txt", "zz.txt"]);
    h.send(Msg::OpenSettings);
    h.settle();
    h.click("set-pages-tab-1").unwrap();
    h.settle();
    h.click("set-folders-first").unwrap();
    h.settle();
    assert_eq!(names(&h), ["a.txt", "sub", "zz.txt"]);
    assert!(!crate::settings::load().folders_first);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("set-pages-tab-2").unwrap();
    h.settle();
    assert_eq!(h.app().settings_page, crate::settings_ui::SettingsPage::Behavior);
    h.click("set-single-click").unwrap();
    h.settle();
    assert!(h.app().behavior.single_click);
    assert!(crate::settings::load().single_click);
    fs::remove_dir_all(&dir).unwrap();
}
