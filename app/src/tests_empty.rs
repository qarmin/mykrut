use std::fs;

use crate::{
    model::{FileManager, Msg},
    placeholder::EmptyState,
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn clean(h: &mut H) {
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn a_folder_with_only_hidden_items_says_so_and_its_button_shows_them() {
    let dir = fixture("empty-hidden");
    fs::remove_file(dir.join("a.txt")).unwrap();
    fs::remove_dir(dir.join("sub")).unwrap();
    let mut h = harness(&dir);
    assert_eq!(h.app().empty_state(0), Some(EmptyState::Folder { hidden: 1 }));
    assert_eq!(h.text("t0-placeholder").as_deref(), Some("This folder is empty"));
    assert_eq!(h.text("t0-placeholder-help").as_deref(), Some("It holds 1 hidden item"));
    clean(&mut h);
    h.click("t0-placeholder-action").unwrap();
    wait_for(&mut h, "hidden item listed", |app| app.tab().len() == 1);
    assert!(h.app().show_hidden);
    assert_eq!(h.app().empty_state(0), None);
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_empty_folder_without_hidden_items_has_no_button() {
    let dir = fixture("empty-plain");
    for name in ["a.txt", ".hidden"] {
        fs::remove_file(dir.join(name)).unwrap();
    }
    fs::remove_dir(dir.join("sub")).unwrap();
    let mut h = harness(&dir);
    assert_eq!(h.app().empty_state(0), Some(EmptyState::Folder { hidden: 0 }));
    assert!(h.text("t0-placeholder-action").is_none());
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_search_says_where_it_looks_then_offers_file_contents_when_nothing_matches() {
    let dir = fixture("empty-search");
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.settle();
    assert_eq!(h.app().empty_state(0), Some(EmptyState::SearchPrompt));
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(h.text("t0-placeholder"), Some(format!("Search in {name}")));
    clean(&mut h);
    h.send(Msg::SearchEdited(crate::screens_empty::NO_MATCH_QUERY.to_owned()));
    wait_for(&mut h, "search done", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    assert_eq!(
        h.app().empty_state(0),
        Some(EmptyState::NoResults {
            contents_searched: false
        })
    );
    clean(&mut h);
    h.click("t0-placeholder-action").unwrap();
    h.settle();
    assert!(h.app().tab().search.as_ref().is_some_and(|s| s.criteria.contents));
    wait_for(&mut h, "contents search done", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    assert_eq!(
        h.app().empty_state(0),
        Some(EmptyState::NoResults {
            contents_searched: true
        })
    );
    assert!(h.text("t0-placeholder-action").is_none());
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn starred_with_nothing_starred_explains_how_to_star() {
    let dir = fixture("empty-starred");
    let mut h = harness(&dir);
    h.send(Msg::ShowStarred);
    wait_for(&mut h, "starred listed", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    assert_eq!(h.app().empty_state(0), Some(EmptyState::NoStarred));
    assert_eq!(h.text("t0-placeholder").as_deref(), Some("No starred files"));
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_that_cannot_be_listed_offers_to_try_again_or_as_root() {
    let dir = fixture("empty-error");
    let mut h = harness(&dir);
    h.send(Msg::Preview(crate::screens::Preview::Error(
        crate::errors::ListingFailure {
            text: "You do not have permission to open this folder".to_owned(),
            denied: true,
            ..Default::default()
        },
    )));
    h.settle();
    assert!(matches!(h.app().empty_state(0), Some(EmptyState::Error(_))));
    assert_eq!(
        h.text("t0-placeholder-title").as_deref(),
        Some("This folder cannot be shown")
    );
    clean(&mut h);
    if !h.app().is_root {
        h.click("t0-placeholder-root").unwrap();
        let opened = crate::spawn::OPENED_AS_ROOT.with(std::cell::RefCell::take);
        assert_eq!(opened, std::slice::from_ref(&dir));
    }
    h.click("t0-placeholder-action").unwrap();
    wait_for(&mut h, "listed again", |app| {
        app.tab().len() == 2 && app.tab().error.is_none()
    });
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_that_is_gone_says_so_without_system_call_names() {
    let dir = fixture("empty-gone");
    let mut h = harness(&dir);
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    fs::remove_dir_all(dir.join("sub")).unwrap();
    h.send(Msg::Refresh);
    wait_for(&mut h, "the failed listing", |app| app.tab().error.is_some());
    assert_eq!(h.app().tab().status(), "This folder no longer exists");
    h.rect("t0-placeholder-root").unwrap_err();
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}
