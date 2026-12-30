use std::{
    fs,
    time::{Duration, SystemTime},
};

use zelazo::{
    app::{Key, Modifiers},
    test::Selector,
};

use crate::{
    listing::SortKey,
    model::{FileManager, Msg},
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
    tests_ops::select_by_name,
};

const OLD: Duration = Duration::from_hours(24 * 90);

fn hits(h: &mut zelazo::test::Harness<FileManager>) -> Vec<String> {
    wait_for(h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    let tab = h.app().tab();
    let mut names: Vec<String> = tab
        .entries()
        .map(|e| e.path.strip_prefix(&tab.current).unwrap().display().to_string())
        .collect();
    names.sort();
    names
}

fn pick_option(h: &mut zelazo::test::Harness<FileManager>, dropdown: &str, option: usize) {
    h.click(format!("{dropdown}-trigger").as_str()).unwrap();
    let rect = h.rect(format!("{dropdown}-option-{option}").as_str()).unwrap();
    h.click(Selector::Point(rect.x + 10.0, rect.y + 5.0)).unwrap();
}

#[test]
fn the_type_filter_alone_lists_matching_files_below_the_folder() {
    let dir = fixture("search-kind");
    fs::write(dir.join("sub/photo.jpg"), b"x").unwrap();
    fs::write(dir.join("song.mp3"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.settle();
    pick_option(&mut h, "t0-search-kind", 3);
    assert_eq!(hits(&mut h), ["sub/photo.jpg"]);
    pick_option(&mut h, "t0-search-kind", 1);
    assert_eq!(hits(&mut h), ["sub"]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_date_filter_drops_old_files() {
    let dir = fixture("search-date");
    let old = dir.join("old-report.txt");
    fs::write(&old, b"x").unwrap();
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(SystemTime::now() - OLD)
        .unwrap();
    fs::write(dir.join("new-report.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("report".to_owned()));
    assert_eq!(hits(&mut h), ["new-report.txt", "old-report.txt"]);
    pick_option(&mut h, "t0-search-date", 3);
    assert_eq!(hits(&mut h), ["new-report.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn contents_search_finds_text_inside_files_but_not_in_binaries() {
    let dir = fixture("search-contents");
    fs::write(dir.join("sub/letter.txt"), "The INVOICE is attached").unwrap();
    fs::write(dir.join("blob.bin"), b"invoice\0\x01").unwrap();
    fs::write(dir.join("invoice.pdf"), b"%PDF").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("invoice".to_owned()));
    assert_eq!(hits(&mut h), ["invoice.pdf"]);
    h.click("t0-search-contents").unwrap();
    assert!(h.app().tab().search.as_ref().unwrap().criteria.contents);
    assert_eq!(hits(&mut h), ["invoice.pdf", "sub/letter.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_size_filter_keeps_files_of_the_chosen_class() {
    let dir = fixture("search-size");
    fs::write(dir.join("small-log.txt"), vec![b'x'; 100]).unwrap();
    fs::write(dir.join("big-log.txt"), vec![b'x'; 64 * 1024]).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("log".to_owned()));
    assert_eq!(hits(&mut h), ["big-log.txt", "small-log.txt"]);
    pick_option(&mut h, "t0-search-size", 2);
    assert_eq!(hits(&mut h), ["big-log.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn search_finds_nested_files_and_close_restores_the_listing() {
    let dir = fixture("search");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/Needle.txt"), b"x").unwrap();
    fs::write(dir.join("sub/other.txt"), b"x").unwrap();
    fs::write(dir.join(".hidden-needle"), b"x").unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    h.settle();
    h.send(Msg::SearchEdited("needle".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 1
    });
    let hit = h.app().tab().entry(0).unwrap();
    assert_eq!(hit.name(), "Needle.txt", "a result shows its own name");
    let location = h.text("t0-row-0-origin").unwrap();
    assert!(
        location.ends_with("/sub/deeper"),
        "and its folder in the location column: {location:?}"
    );
    assert_eq!(h.text("t0-sort-8-label").as_deref(), Some("Location"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::SearchClose);
    h.settle();
    assert_eq!(h.app().tab().len(), 2);
    assert!(h.app().tab().search.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_query_discards_results_of_the_old_one() {
    let dir = fixture("search2");
    fs::write(dir.join("alpha.txt"), b"x").unwrap();
    fs::write(dir.join("beta.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("alpha".to_owned()));
    h.send(Msg::SearchEdited("beta".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() >= 1
    });
    let names: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(names, ["beta.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn open_item_location_leaves_the_results_and_selects_the_hit_in_its_folder() {
    let dir = fixture("locate");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/Needle.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("needle".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 1
    });
    crate::tests_ops::pick(&mut h, 0, crate::menu::Action::OpenLocation);
    wait_for(&mut h, "folder of the hit", |app| {
        app.tab().search.is_none() && app.tab().selected.len() == 1 && !app.tab().loading
    });
    let tab = h.app().tab();
    assert_eq!(tab.current, dir.join("sub/deeper"));
    assert_eq!(tab.entry(tab.cursor.unwrap()).unwrap().name(), "Needle.txt");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn with_typing_set_to_search_a_letter_over_the_files_starts_a_search_with_it() {
    let dir = fixture("search-typing");
    fs::write(dir.join("sub/apple.txt"), b"x").unwrap();
    fs::write(dir.join("banana.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('b'), Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().tab().search.is_none(), "the default finds a name");
    assert_eq!(h.app().tab().selected_paths(), [dir.join("banana.txt")]);

    h.send(Msg::SetTyping(crate::behavior::Typing::StartSearch));
    h.press_key(Key::Char('a'), Modifiers::NONE).unwrap();
    h.settle();
    h.press_key(Key::Char('p'), Modifiers::NONE).unwrap();
    h.settle();
    let query = h.app().tab().search.as_ref().map(|s| s.criteria.query.clone());
    assert_eq!(
        query.as_deref(),
        Some("ap"),
        "the second letter lands in the focused field after the first"
    );
    assert_eq!(hits(&mut h), ["sub/apple.txt"]);
    h.type_text("t0-search", "p").unwrap();
    assert_eq!(h.text("t0-search").as_deref(), Some("app"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn nothing_goes_into_the_folder_behind_a_list_of_files() {
    let dir = fixture("search-paste");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    for open in [Msg::SearchOpen, Msg::ShowStarred, Msg::ShowRecent] {
        h.send(open);
        h.settle();
        for put in [Msg::Paste, Msg::StartNewFolder, Msg::StartNewFile, Msg::PasteLinks] {
            h.send(put);
            h.settle();
            assert!(h.app().transfers.is_empty() && h.app().dialog.is_none());
            assert!(
                h.app()
                    .status_note
                    .as_deref()
                    .unwrap_or_default()
                    .contains("several folders")
            );
        }
        h.send(Msg::SearchClose);
        h.settle();
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_order_and_the_view_of_a_list_are_not_those_of_the_folder_behind_it() {
    let dir = fixture("search-looks");
    let mut h = harness(&dir);
    let before = h.app().tab().sort;
    for open in [Msg::SearchOpen, Msg::ShowStarred] {
        h.send(open.clone());
        h.settle();
        h.send(Msg::SortBy(SortKey::Size));
        h.send(Msg::SetViewMode(ViewMode::Grid));
        h.settle();
        h.send(Msg::SearchClose);
        h.settle();
        assert_eq!(
            (h.app().tab().sort, h.app().tab().mode),
            (before, ViewMode::List),
            "{open:?}"
        );
    }
    h.send(Msg::ShowStarred);
    h.settle();
    let tab = h.app().tab();
    assert_eq!(
        (tab.sort.key, tab.mode),
        (SortKey::Size, ViewMode::Grid),
        "a place remembers its own"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn results_follow_a_rename_and_lose_what_is_deleted_and_can_be_searched_again() {
    let dir = fixture("search-follow");
    fs::write(dir.join("sub/note-one.txt"), b"x").unwrap();
    fs::write(dir.join("sub/note-two.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("note".to_owned()));
    assert_eq!(hits(&mut h), ["sub/note-one.txt", "sub/note-two.txt"]);
    select_by_name(&mut h, "note-one.txt");
    h.send(Msg::StartRename);
    h.send(Msg::DialogInput("note-new.txt".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the new name", |app| {
        app.tab().entries().any(|e| e.name() == "note-new.txt")
    });
    assert_eq!(hits(&mut h), ["sub/note-new.txt", "sub/note-two.txt"]);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("sub/note-new.txt")]);
    fs::remove_file(dir.join("sub/note-two.txt")).unwrap();
    h.send(Msg::Finished(Ok(String::new())));
    wait_for(&mut h, "the deleted one is gone", |app| app.tab().len() == 1);
    fs::write(dir.join("sub/note-three.txt"), b"x").unwrap();
    h.press_key(Key::F(5), Modifiers::NONE).unwrap();
    wait_for(&mut h, "searched again", |app| app.tab().len() == 2);
    assert_eq!(hits(&mut h), ["sub/note-new.txt", "sub/note-three.txt"]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_search_ends_when_its_tab_is_closed() {
    use std::sync::atomic::Ordering;
    let dir = fixture("search-closed");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("a".to_owned()));
    let generation = h.app().tab().search.as_ref().unwrap().generation.clone();
    let mine = generation.load(Ordering::Acquire);
    h.send(Msg::CloseTab(h.app().active));
    assert_ne!(
        generation.load(Ordering::Acquire),
        mine,
        "the walk sees that nobody waits for it"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_search_says_when_there_is_more_than_it_lists() {
    let dir = fixture("search-more");
    let many = dir.join("many");
    fs::create_dir(&many).unwrap();
    for i in 0..5001 {
        fs::File::create(many.join(format!("hit{i}"))).unwrap();
    }
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("hit".to_owned()));
    assert_eq!(hits(&mut h).len(), 5000);
    assert_eq!(h.app().status(), "the first 5000 results, there are more");
    fs::remove_file(many.join("hit0")).unwrap();
    h.send(Msg::SearchEdited("hi".to_owned()));
    assert_eq!(hits(&mut h).len(), 5000);
    assert_eq!(h.app().status(), "5000 files");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wildcards_in_a_search_match_whole_names() {
    let dir = fixture("search-wildcards");
    for name in ["one.LOG", "one.log.txt", "what?.md"] {
        fs::write(dir.join("sub").join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    for (query, expected) in [
        ("*.log", vec!["sub/one.LOG"]),
        ("o?e*", vec!["sub/one.LOG", "sub/one.log.txt"]),
        ("*.log; *.md", vec!["sub/one.LOG", "sub/what?.md"]),
        ("t?.md", vec!["sub/what?.md"]),
        (".log", vec!["sub/one.LOG", "sub/one.log.txt"]),
    ] {
        h.send(Msg::SearchEdited(query.to_owned()));
        assert_eq!(hits(&mut h), expected, "{query}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
