use std::fs;

use crate::{
    model::Msg,
    mount_table::SERVER_IN_TEST,
    tests::{fixture, harness_with, wait_for},
    watcher::HOLD_NEXT_WORKER,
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

#[test]
fn a_file_made_while_a_folder_is_being_opened_is_shown() {
    let dir = fixture("watch-begin");
    for i in 0..BIG {
        fs::write(dir.join(format!("sub/f{i:05}.txt")), b"").unwrap();
    }
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    h.send(Msg::Go(dir.join("sub")));
    // the head of the listing is here, the rest is being read
    wait_for(&mut h, "the head", |app| app.tab().len() > 0);
    fs::write(dir.join("sub/new.txt"), b"x").unwrap();
    wait_for(&mut h, "the new file", |app| {
        app.tab().entries().any(|e| e.name() == "new.txt")
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_open_folder_that_is_removed_gives_way_to_the_one_above() {
    let dir = fixture("watch-removed");
    let inner = dir.join("sub/inner");
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("file.txt"), b"x").unwrap();
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    h.send(Msg::Go(inner));
    wait_for(&mut h, "the listing", |app| !app.tab().loading && app.tab().len() == 1);
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&app.tab().current));
    fs::remove_dir_all(dir.join("sub")).unwrap();
    wait_for(&mut h, "the folder above", |app| {
        app.tab().current == dir && !app.tab().loading && app.tab().len() == 1
    });
    assert!(
        h.app()
            .status_note
            .as_deref()
            .is_some_and(|note| note.contains("inner"))
    );
    assert!(h.app().dialog.is_none());

    fs::create_dir(dir.join("again")).unwrap();
    wait_for(&mut h, "the folder above is watched", |app| app.tab().len() == 2);
    h.send(Msg::Go(dir.join("again")));
    wait_for(&mut h, "the listing", |app| !app.tab().loading);
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&app.tab().current));
    fs::rename(dir.join("again"), dir.join("renamed")).unwrap();
    wait_for(&mut h, "the folder above after a rename", |app| {
        app.tab().current == dir
    });
    h.send(Msg::SetAutoRefresh(false));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_replaced_by_a_new_one_of_its_name_is_still_watched() {
    let dir = fixture("watch-replaced");
    let mut h = harness_with(&dir, |app| app.auto_refresh = true);
    h.send(Msg::Go(dir.join("sub")));
    wait_for(&mut h, "the listing", |app| !app.tab().loading);
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&app.tab().current));
    fs::remove_dir(dir.join("sub")).unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/one.txt"), b"x").unwrap();
    wait_for(&mut h, "the new folder", |app| app.tab().len() == 1);
    assert_eq!(h.app().tab().current, dir.join("sub"));
    wait_for(&mut h, "the new watch", |app| app.watch.is_on(&app.tab().current));
    fs::write(dir.join("sub/two.txt"), b"x").unwrap();
    wait_for(&mut h, "a change of the new folder", |app| app.tab().len() == 2);
    h.send(Msg::SetAutoRefresh(false));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_server_that_hangs_does_not_stop_the_watches_of_disks() {
    let dir = fixture("watch-server");
    let server = dir.join("server");
    fs::create_dir(&server).unwrap();
    SERVER_IN_TEST.set(Some(server.clone()));
    let mut h = harness_with(&dir, |_| {});
    h.send(Msg::Go(server.clone()));
    wait_for(&mut h, "the listing", |app| {
        !app.tab().loading && app.tab().current == server
    });
    let (release, held) = std::sync::mpsc::channel();
    HOLD_NEXT_WORKER.set(Some(held));
    h.send(Msg::SetAutoRefresh(true));
    h.send(Msg::Go(dir.join("sub")));
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&app.tab().current));
    fs::write(dir.join("sub/new.txt"), b"x").unwrap();
    wait_for(&mut h, "the new file", |app| app.tab().len() == 1);
    drop(release);
    h.send(Msg::SetAutoRefresh(false));
    SERVER_IN_TEST.set(None);
    fs::remove_dir_all(&dir).unwrap();
}
