use std::fs;

use crate::{
    dir_counts::Reach,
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
    assert_eq!(h.app().dir_counts.mode, Reach::Never);
    assert_eq!(size_text(&h, "sub").as_deref(), Some(""));
    assert_eq!(crate::settings::load().count_items, Reach::Never.index());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

fn names(h: &H) -> Vec<String> {
    h.app().tab().entries().map(|e| e.name().to_owned()).collect()
}

fn folder_of(dir: &std::path::Path, name: &str, items: usize) {
    fs::create_dir_all(dir.join(name)).unwrap();
    for i in 0..items {
        fs::write(dir.join(name).join(format!("f{i}")), b"").unwrap();
    }
}

#[test]
fn sorting_by_size_orders_folders_by_their_item_count() {
    let dir = fixture("counts-sort");
    for (name, items) in [("alpha", 5), ("beta", 1), ("gamma", 9)] {
        folder_of(&dir, name, items);
    }
    // far more folders than one screen and one batch hold
    for i in 0..150 {
        folder_of(&dir, &format!("many{i:03}"), 2 + usize::from(i == 149) * 20);
    }
    let mut h = harness(&dir);
    counted(&mut h);
    h.send(Msg::SortBy(crate::listing::SortKey::Size));
    counted(&mut h);
    let ascending = names(&h);
    assert_eq!(ascending.first().map(String::as_str), Some("sub"), "{ascending:?}");
    assert_eq!(ascending.get(1).map(String::as_str), Some("beta"));
    assert_eq!(ascending[151..154], ["alpha", "gamma", "many149"]);

    h.send(Msg::SortBy(crate::listing::SortKey::Size));
    counted(&mut h);
    assert_eq!(names(&h)[..3], ["many149", "gamma", "alpha"]);

    h.click("t0-row-1").unwrap();
    assert!(h.app().tab().selected.contains(&dir.join("gamma")));
    folder_of(&dir, "gamma", 40);
    h.send(Msg::Refresh);
    counted(&mut h);
    assert_eq!(names(&h)[..2], ["gamma", "many149"], "a folder that grew moves");
    assert!(h.app().tab().selected.contains(&dir.join("gamma")));

    h.send(Msg::SetCountItems(Reach::Never));
    h.settle();
    assert_eq!(
        names(&h)[..2],
        ["alpha", "beta"],
        "without counts folders keep the order of names"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
