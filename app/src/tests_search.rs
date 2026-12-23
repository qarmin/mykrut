use std::{
    fs,
    time::{Duration, SystemTime},
};

use zelazo::{
    app::{Key, Modifiers},
    test::Selector,
};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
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
