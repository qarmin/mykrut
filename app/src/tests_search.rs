use std::{
    fs,
    time::{Duration, SystemTime},
};

use zelazo::test::Selector;

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

const OLD: Duration = Duration::from_hours(24 * 90);

fn hits(h: &mut zelazo::test::Harness<FileManager>) -> Vec<String> {
    wait_for(h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    let mut names: Vec<String> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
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
    pick_option(&mut h, "search-kind", 3);
    assert_eq!(hits(&mut h), ["sub/photo.jpg"]);
    pick_option(&mut h, "search-kind", 1);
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
    pick_option(&mut h, "search-date", 3);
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
    h.click("search-contents").unwrap();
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
    pick_option(&mut h, "search-size", 2);
    assert_eq!(hits(&mut h), ["big-log.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}
