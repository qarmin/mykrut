use std::fs;

use crate::{
    dir_counts::CountItems,
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn size_text(h: &H, name: &str) -> Option<String> {
    let row = (0..h.app().tab().len()).find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))?;
    h.text(format!("t0-row-{row}-size").as_str())
}

fn counted(h: &mut H) {
    wait_for(h, "folder counts", |app| app.counts_pending() == 0);
    h.settle();
}

#[test]
fn folder_rows_show_their_item_count() {
    let dir = fixture("counts");
    for name in ["one", "two", "three", ".secret"] {
        fs::write(dir.join("sub").join(name), b"").unwrap();
    }
    fs::create_dir(dir.join("single")).unwrap();
    fs::write(dir.join("single/only"), b"").unwrap();
    fs::create_dir(dir.join("none")).unwrap();
    let mut h = harness(&dir);
    counted(&mut h);
    assert_eq!(size_text(&h, "sub").as_deref(), Some("3 items"));
    assert_eq!(size_text(&h, "single").as_deref(), Some("1 item"));
    assert_eq!(size_text(&h, "none").as_deref(), Some("0 items"));
    assert_eq!(size_text(&h, "a.txt").as_deref(), Some("5 B"));

    h.send(Msg::ShowHidden(true));
    counted(&mut h);
    assert_eq!(size_text(&h, "sub").as_deref(), Some("4 items"));

    fs::write(dir.join("sub/four"), b"").unwrap();
    h.send(Msg::Refresh);
    counted(&mut h);
    assert_eq!(
        size_text(&h, "sub").as_deref(),
        Some("5 items"),
        "a changed folder is counted again"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn counting_can_be_turned_off_and_the_choice_persists() {
    let dir = fixture("counts-off");
    let mut h = harness(&dir);
    counted(&mut h);
    assert_eq!(size_text(&h, "sub").as_deref(), Some("0 items"));
    h.send(Msg::OpenSettings);
    h.send(Msg::SettingsPage(crate::settings_ui::SettingsPage::Behavior));
    h.settle();
    h.click("set-count-2").unwrap();
    h.settle();
    assert_eq!(h.app().dir_counts.mode, CountItems::Never);
    assert_eq!(size_text(&h, "sub").as_deref(), Some(""));
    assert_eq!(crate::settings::load().count_items, CountItems::Never.index());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
