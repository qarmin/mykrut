use std::fs;

use crate::{
    model::Msg,
    tests::{fixture, harness_with, wait_for},
};

/// More than the head a big folder shows first while the rest streams in.
const BIG: usize = 2600;

#[test]
fn a_change_in_a_big_folder_reloads_it_without_a_partial_listing_or_a_loading_note() {
    let dir = fixture("watch-big");
    for i in 0..BIG {
        fs::write(dir.join(format!("f{i:05}.txt")), b"").unwrap();
    }
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    wait_for(&mut h, "the listing", |app| !app.tab().loading && app.tab().len() > BIG);
    let before = h.app().tab().len();
    fs::write(dir.join("new.txt"), b"x").unwrap();
    let mut shrank = false;
    let mut loading_note = false;
    wait_for(&mut h, "the watcher", |app| {
        shrank |= app.tab().len() < before;
        loading_note |= app.status().contains("Loading");
        app.tab().entries().any(|e| e.name() == "new.txt")
    });
    assert!(!shrank, "the shown listing never dropped to the streamed head");
    assert!(!loading_note, "no Loading note in the status bar");
    assert_eq!(h.app().tab().len(), before + 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reading_files_in_a_watched_folder_does_not_reload_it() {
    let dir = fixture("watch-read");
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    wait_for(&mut h, "the listing", |app| !app.tab().loading);
    let token = h.app().tab().listing_token;
    for _ in 0..5 {
        fs::read(dir.join("a.txt")).unwrap();
    }
    for _ in 0..20 {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        h.app().tab().listing_token,
        token,
        "opening a file is no change of the folder"
    );
    fs::write(dir.join("b.txt"), b"x").unwrap();
    wait_for(&mut h, "a real change", |app| {
        app.tab().entries().any(|e| e.name() == "b.txt")
    });
    h.send(Msg::SetAutoRefresh(false));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reload_after_our_own_operation_drops_the_watch_reload_of_the_same_changes() {
    let dir = fixture("watch-own");
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    wait_for(&mut h, "the listing", |app| !app.tab().loading);
    fs::write(dir.join("copied.txt"), b"x").unwrap();
    wait_for(&mut h, "the watch event", |app| !app.watch_dirty.is_empty());
    h.send(Msg::Finished(Ok("Copied 1 item".to_owned())));
    wait_for(&mut h, "the reload", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "copied.txt")
    });
    let token = h.app().tab().listing_token;
    for _ in 0..30 {
        h.advance(100);
        h.settle();
    }
    assert_eq!(
        h.app().tab().listing_token,
        token,
        "no second listing of the same change"
    );
    h.send(Msg::SetAutoRefresh(false));
    fs::remove_dir_all(&dir).unwrap();
}
