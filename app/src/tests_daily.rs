//! What people do every day with files, names and folders that are a little unusual.

use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::Path,
};

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
    tests_ops::{go, select_by_name},
};

type H = Harness<FileManager>;

const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    shift: true,
    ..Modifiers::NONE
};
const REFUSED: &str = "You do not have permission to do this";
const GONE: &str = "The file or folder no longer exists";

fn idle(h: &mut H) {
    wait_for(h, "the end of the work", |app| {
        app.transfers.is_empty() && !app.tab().loading
    });
    h.settle();
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != ".hidden")
        .collect();
    names.sort();
    names
}

fn copy(h: &mut H, name: &str) {
    select_by_name(h, name);
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
}

fn paste(h: &mut H) {
    h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap();
    idle(h);
}

fn undo(h: &mut H) {
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    idle(h);
}

fn rename(h: &mut H, name: &str, new: &str) {
    select_by_name(h, name);
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.send(Msg::DialogInput(new.to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    idle(h);
}

fn new_folder(h: &mut H, name: &str) {
    h.press_key(Key::Char('n'), CTRL_SHIFT).unwrap();
    h.settle();
    h.send(Msg::DialogInput(name.to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    idle(h);
}

fn told(h: &mut H, text: &str) {
    wait_for(h, text, |app| app.status().contains(text));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn copies_of_files_keep_their_extension_and_a_folder_has_none() {
    let dir = fixture("daily-copies");
    fs::write(dir.join("data.tar.gz"), b"x").unwrap();
    fs::create_dir(dir.join("v1.2")).unwrap();
    let mut h = harness(&dir);
    for name in ["data.tar.gz", "v1.2"] {
        copy(&mut h, name);
        paste(&mut h);
        paste(&mut h);
    }
    let expected = [
        "a.txt",
        "data (1).tar.gz",
        "data (2).tar.gz",
        "data.tar.gz",
        "sub",
        "v1.2",
        "v1.2 (1)",
        "v1.2 (2)",
    ];
    assert_eq!(names(&dir), expected);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_case_of_a_name_changes() {
    let dir = fixture("daily-case");
    let mut h = harness(&dir);
    rename(&mut h, "a.txt", "A.TXT");
    assert_eq!(names(&dir), ["A.TXT", "sub"]);
    undo(&mut h);
    wait_for(&mut h, "the old name", |app| {
        app.tab().entries().any(|e| e.name() == "a.txt")
    });
    assert_eq!(names(&dir), ["a.txt", "sub"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_does_not_go_into_itself_and_a_link_in_it_to_itself_stays_a_link() {
    let dir = fixture("daily-loop");
    std::os::unix::fs::symlink(".", dir.join("sub/loop")).unwrap();
    let mut h = harness(&dir);
    copy(&mut h, "sub");
    go(&mut h, &dir.join("sub"));
    paste(&mut h);
    told(&mut h, "A folder cannot go into itself");
    assert_eq!(names(&dir.join("sub")), ["loop"]);
    go(&mut h, &dir);
    paste(&mut h);
    assert!(dir.join("sub (1)/loop").is_symlink());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_went_away_meanwhile_is_told_and_the_others_are_pasted() {
    let dir = fixture("daily-gone");
    fs::write(dir.join("b.txt"), b"x").unwrap();
    let dest = dir.join("sub");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt"), dir.join("b.txt")]);
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    fs::remove_file(dir.join("a.txt")).unwrap();
    go(&mut h, &dest);
    paste(&mut h);
    told(&mut h, &format!("a.txt: {GONE}"));
    assert_eq!(names(&dest), ["b.txt"]);

    fs::remove_file(dir.join("b.txt")).unwrap();
    select_by_name(&mut h, "b.txt");
    paste(&mut h);
    told(&mut h, GONE);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_name_that_is_not_utf8_is_copied_and_renamed_and_comes_back_as_it_was() {
    let dir = fixture("daily-bytes");
    let odd = dir.join(OsStr::from_bytes(b"caf\xe9.txt"));
    fs::write(&odd, b"x").unwrap();
    let mut h = harness(&dir);
    let shown = h
        .app()
        .tab()
        .entries()
        .find(|e| e.path == odd)
        .unwrap()
        .name()
        .to_owned();
    copy(&mut h, &shown);
    paste(&mut h);
    assert!(dir.join(OsStr::from_bytes(b"caf\xe9 (1).txt")).exists());
    rename(&mut h, &shown, "cafe.txt");
    assert!(dir.join("cafe.txt").exists() && !odd.exists());
    undo(&mut h);
    told(&mut h, "Undone");
    assert!(odd.exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn polish_letters_find_a_name_typed_over_the_files() {
    let dir = fixture("daily-letters");
    for name in ["łąka.txt", "Żaba.txt", "zebra.txt"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    let order: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(order, ["sub", "a.txt", "łąka.txt", "Żaba.txt", "zebra.txt"]);
    h.click("t0-row-0").unwrap();
    for (letter, name) in [('ż', "Żaba.txt"), ('ł', "łąka.txt")] {
        h.press_key(Key::Char(letter), Modifiers::NONE).unwrap();
        h.settle();
        assert_eq!(h.app().tab().selected_paths(), [dir.join(name)]);
        h.send(Msg::TypeAheadDone);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_in_place_of_a_folder_warns_that_the_folder_goes() {
    let dir = fixture("daily-clash");
    fs::write(dir.join("sub/b"), b"file").unwrap();
    fs::create_dir(dir.join("b")).unwrap();
    fs::write(dir.join("b/inside"), b"x").unwrap();
    let mut h = harness(&dir);
    go(&mut h, &dir.join("sub"));
    copy(&mut h, "b");
    go(&mut h, &dir);
    h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "the question", |app| app.conflicting().is_some());
    h.settle();
    h.rect("conflict-loss").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("conflict-both").unwrap();
    idle(&mut h);
    assert_eq!(names(&dir), ["a.txt", "b", "b (1)", "sub"]);
    assert!(dir.join("b/inside").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_in_the_trash_does_not_come_back_over_a_newer_one() {
    const NAME: &str = "daily-trash.txt";
    let dir = fixture("daily-trash");
    // the trash is shared with other tests, which look for their a.txt in it
    fs::write(dir.join(NAME), b"older").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, NAME);
    h.press_key(Key::Delete, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the file gone", |app| {
        app.tab().entries().all(|e| e.name() != NAME)
    });
    fs::write(dir.join(NAME), b"newer").unwrap();
    undo(&mut h);
    told(&mut h, "An item with this name already exists");
    assert_eq!(fs::read(dir.join(NAME)).unwrap(), b"newer");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_read_only_folder_says_why_nothing_happens_until_the_next_click() {
    let dir = fixture("daily-ro");
    let ro = dir.join("sub");
    fs::write(ro.join("x.txt"), b"x").unwrap();
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    let mut h = harness(&dir);
    copy(&mut h, "a.txt");
    go(&mut h, &ro);
    let steps: [fn(&mut H); 4] = [
        paste,
        |h| rename(h, "x.txt", "y.txt"),
        |h| new_folder(h, "new"),
        |h| {
            h.press_key(Key::Delete, Modifiers::NONE).unwrap();
        },
    ];
    for step in steps {
        step(&mut h);
        told(&mut h, REFUSED);
        h.press_key(Key::Escape, Modifiers::NONE).unwrap();
        select_by_name(&mut h, "x.txt");
        assert!(h.app().status().contains("x.txt selected"), "{}", h.app().status());
    }
    assert_eq!(names(&ro), ["x.txt"]);
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_error_of_a_refused_name_goes_with_its_dialog() {
    let dir = fixture("daily-names");
    let mut h = harness(&dir);
    new_folder(&mut h, "");
    assert!(h.app().error.is_some());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    new_folder(&mut h, "fine");
    told(&mut h, "Folder created");
    assert_eq!(names(&dir), ["a.txt", "fine", "sub"]);
    fs::remove_dir_all(&dir).unwrap();
}

fn submit_path(h: &mut H, text: &str) {
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    h.send(Msg::PathEdited(text.to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(h, "the typed path", |app| !app.tab().editing_path);
    idle(h);
}

#[test]
fn the_path_of_a_file_shows_it_in_its_folder() {
    let dir = fixture("daily-path");
    let sub = dir.join("sub");
    fs::write(sub.join("ż b.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    for typed in [
        format!(" {} ", sub.join("ż b.txt").display()),
        mykrut_core::uri::file_uri(&sub.join("ż b.txt")),
        "sub/ż b.txt".to_owned(),
    ] {
        submit_path(&mut h, &typed);
        wait_for(&mut h, &typed, |app| app.tab().current == sub && !app.tab().loading);
        assert_eq!(h.app().tab().selected_paths(), [sub.join("ż b.txt")], "{typed}");
        go(&mut h, &dir);
    }
    submit_path(&mut h, "sub");
    wait_for(&mut h, "sub", |app| app.tab().current == sub);
    submit_path(&mut h, "/nowhere/at all");
    told(&mut h, "There is nothing at /nowhere/at all");
    assert_eq!(h.app().tab().current, sub);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_renamed_folder_takes_along_its_tab_bookmark_and_look() {
    let dir = fixture("daily-follow");
    let (one, two) = (dir.join("one"), dir.join("two"));
    fs::create_dir_all(one.join("deep")).unwrap();
    fs::write(one.join("x.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    go(&mut h, &one);
    h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
    h.press_key(Key::Char('d'), Modifiers::CTRL).unwrap();
    go(&mut h, &one.join("deep"));
    h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    idle(&mut h);
    select_by_name(&mut h, "x.txt");
    h.press_key(Key::Char('t'), Modifiers::CTRL).unwrap();
    go(&mut h, &dir);
    let whole = |h: &H, folder: &Path| {
        let app = h.app();
        let tab = app.tab_at(0);
        assert_eq!(tab.current, folder);
        assert_eq!(tab.selected_paths(), [folder.join("x.txt")]);
        assert!(tab.back.contains(&folder.join("deep")), "{:?}", tab.back);
        assert!(app.folder_views.contains_key(folder));
        let mark = app.bookmarks.entries.last().unwrap();
        assert_eq!(Path::new(&mark.path), folder);
        assert_eq!(folder.file_name().unwrap(), mark.name.as_str());
        assert!(tab.error.is_none() && tab.len() == 2);
    };
    whole(&h, &one);
    rename(&mut h, "one", "two");
    wait_for(&mut h, "all tabs", |app| app.tabs.iter().all(|t| !t.loading));
    whole(&h, &two);
    undo(&mut h);
    wait_for(&mut h, "the old name", |app| {
        app.tabs.iter().all(|t| !t.loading) && app.tab_at(0).current == one
    });
    whole(&h, &one);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_empty_folder_removed_while_it_is_shown_gives_way_to_the_one_above() {
    let dir = fixture("daily-empty-gone");
    let mut h = harness(&dir);
    go(&mut h, &dir.join("sub"));
    fs::remove_dir(dir.join("sub")).unwrap();
    h.press_key(Key::F(5), Modifiers::NONE).unwrap();
    wait_for(&mut h, "the folder above", |app| {
        app.tab().current == dir && !app.tab().loading
    });
    told(&mut h, "was removed or renamed");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn enter_on_an_unchanged_name_with_spaces_at_its_ends_changes_nothing() {
    let dir = fixture("daily-spaces");
    fs::write(dir.join(" lead.txt "), b"x").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, " lead.txt ");
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    idle(&mut h);
    assert_eq!(names(&dir), [" lead.txt ", "a.txt", "sub"]);
    assert!(h.app().undo_stack.is_empty() && h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_note_about_search_results_goes_with_them() {
    let dir = fixture("daily-search-note");
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("a.txt".to_owned()));
    wait_for(&mut h, "the results", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    h.send(Msg::Paste);
    let refused = "These files are in several folders";
    told(&mut h, refused);
    h.send(Msg::SearchClose);
    idle(&mut h);
    assert!(!h.app().status().contains(refused), "{}", h.app().status());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_a_broken_link_or_a_file_that_is_gone_says_so() {
    let dir = fixture("daily-broken-link");
    std::os::unix::fs::symlink("nowhere", dir.join("dead")).unwrap();
    let mut h = harness(&dir);
    fs::remove_file(dir.join("a.txt")).unwrap();
    for (name, text) in [
        ("dead", "The link dead is broken: there is nothing at nowhere"),
        ("a.txt", "a.txt no longer exists"),
    ] {
        select_by_name(&mut h, name);
        h.press_key(Key::Enter, Modifiers::NONE).unwrap();
        told(&mut h, text);
    }
    assert!(crate::spawn::LAUNCHED.with_borrow(Vec::is_empty));
    fs::remove_dir_all(&dir).unwrap();
}
