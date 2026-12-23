//! Every folder a tab has shown keeps its own scroll position.

use std::{fs, path::Path};

use zelazo::test::Harness;

use crate::{
    model::{FileManager, Msg},
    tab::ViewMode,
    tests::{fixture, harness},
};

const FILES: usize = 200;
const FAR: f32 = 1500.0;

/// A folder of many files with the folder `sub`, which has as many.
fn two_long_folders(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    for folder in [dir.clone(), dir.join("sub")] {
        for i in 0..FILES {
            fs::write(folder.join(format!("file-{i:03}.txt")), b"x").unwrap();
        }
    }
    dir
}

fn scrolled_to(h: &mut Harness<FileManager>, key: &str) -> f64 {
    f64::from(h.layout().unwrap().get(&key.into()).unwrap().scroll.height)
}

fn go(h: &mut Harness<FileManager>, folder: &Path) {
    h.send(Msg::Go(folder.to_path_buf()));
    h.settle();
    assert_eq!(h.app().tab().current, folder);
}

#[test]
fn a_folder_opens_at_its_top_and_back_returns_to_where_it_was() {
    let dir = two_long_folders("scroll-history");
    let mut h = harness(&dir);
    for (mode, key) in [(ViewMode::List, "files-0"), (ViewMode::Grid, "grid-0")] {
        h.send(Msg::SetDefaultView(mode));
        h.send(Msg::SetViewMode(mode));
        h.settle();
        h.scroll(key, 0.0, FAR).unwrap();
        h.settle();
        let left = scrolled_to(&mut h, key);
        assert!(left > 100.0, "{mode:?}: {left}");
        go(&mut h, &dir.join("sub"));
        assert_eq!(scrolled_to(&mut h, key), 0.0, "{mode:?}");
        h.scroll(key, 0.0, 300.0).unwrap();
        h.settle();
        let inner = scrolled_to(&mut h, key);
        h.send(Msg::Back);
        h.settle();
        assert_eq!(scrolled_to(&mut h, key), left, "{mode:?}");
        h.send(Msg::Forward);
        h.settle();
        assert_eq!(scrolled_to(&mut h, key), inner, "{mode:?}");
        h.send(Msg::Back);
        h.settle();
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_tab_left_and_shown_again_is_where_it_was() {
    let dir = two_long_folders("scroll-tabs");
    let mut h = harness(&dir);
    h.click("t0-row-3").unwrap();
    h.scroll("files-0", 0.0, FAR).unwrap();
    h.settle();
    let first = scrolled_to(&mut h, "files-0");
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(scrolled_to(&mut h, "files-1"), 0.0);
    h.scroll("files-1", 0.0, 300.0).unwrap();
    h.settle();
    let second = scrolled_to(&mut h, "files-1");
    h.send(Msg::SelectTab(0));
    h.settle();
    assert_eq!(scrolled_to(&mut h, "files-0"), first);
    h.send(Msg::SelectTab(1));
    h.settle();
    assert_eq!(scrolled_to(&mut h, "files-1"), second);
    // the tab that takes the place of a closed one keeps its own position
    h.send(Msg::SelectTab(0));
    h.settle();
    h.send(Msg::CloseTab(0));
    h.settle();
    assert_eq!(scrolled_to(&mut h, "files-0"), second);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_item_selected_out_of_sight_does_not_pull_the_list_back() {
    let dir = two_long_folders("scroll-refresh");
    let mut h = harness(&dir);
    h.click("t0-row-3").unwrap();
    h.scroll("files-0", 0.0, FAR).unwrap();
    h.settle();
    let far = scrolled_to(&mut h, "files-0");
    h.send(Msg::Refresh);
    h.settle();
    assert_eq!(scrolled_to(&mut h, "files-0"), far);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn going_up_shows_the_folder_it_came_from() {
    let dir = fixture("scroll-up");
    for i in 0..FILES {
        fs::create_dir(dir.join(format!("folder-{i:03}"))).unwrap();
    }
    let mut h = harness(&dir);
    let inner = dir.join("folder-150");
    go(&mut h, &inner);
    h.send(Msg::Up);
    h.settle();
    let row = h.app().tab().cursor.expect("the folder left is current");
    assert_eq!(h.app().tab().entry(row).unwrap().path, inner);
    let (row, list) = (
        h.rect(format!("t0-row-{row}").as_str()).unwrap(),
        h.rect("files-0").unwrap(),
    );
    assert!(
        row.y >= list.y - 1.0 && row.bottom() <= list.bottom() + 1.0,
        "{row:?} {list:?}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_view_chosen_in_one_folder_stays_in_that_folder() {
    let dir = two_long_folders("view-per-folder");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let other = h
        .app()
        .split
        .unwrap()
        .into_iter()
        .find(|t| *t != h.app().active)
        .unwrap();
    h.send(Msg::SetViewMode(ViewMode::Grid));
    h.settle();
    go(&mut h, &dir.join("sub"));
    assert_eq!(h.app().tab().mode, ViewMode::List, "a folder without a view of its own");
    h.send(Msg::Finished(Ok(String::new())));
    h.settle();
    assert_eq!(h.app().tab_at(other).mode, ViewMode::List, "a reload switches nothing");
    h.send(Msg::Back);
    h.settle();
    assert_eq!(h.app().tab().mode, ViewMode::Grid);
    fs::remove_dir_all(&dir).unwrap();
}
