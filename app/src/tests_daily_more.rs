//! More of what people do every day: opening, copying and searching while names change.

use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
    tests_daily::{CTRL_SHIFT, copy, idle, names, paste, rename, submit_path, told, undo},
    tests_ops::{go, select_by_name},
};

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

#[test]
fn copied_and_cut_files_are_pasted_from_where_they_were_renamed_or_moved_to() {
    let dir = fixture("daily-held");
    let sub = dir.join("sub");
    let mut h = harness(&dir);
    copy(&mut h, "a.txt");
    rename(&mut h, "a.txt", "b.txt");
    paste(&mut h);
    assert_eq!(names(&dir), ["b (1).txt", "b.txt", "sub"]);
    select_by_name(&mut h, "b.txt");
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    rename(&mut h, "sub", "other");
    rename(&mut h, "b.txt", "c.txt");
    assert!(h.app().clipboard.is_cut(&dir.join("c.txt")));
    undo(&mut h);
    assert!(h.app().clipboard.is_cut(&dir.join("b.txt")));
    undo(&mut h);
    go(&mut h, &sub);
    paste(&mut h);
    assert_eq!(
        (names(&dir).as_slice(), names(&sub).as_slice()),
        (
            ["b (1).txt", "sub"].map(String::from).as_slice(),
            ["b.txt"].map(String::from).as_slice()
        )
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_closed_tab_reopens_at_its_renamed_folder() {
    let dir = fixture("daily-closed-tab");
    let mut h = harness(&dir);
    h.press_key(Key::Char('t'), Modifiers::CTRL).unwrap();
    go(&mut h, &dir.join("sub"));
    h.press_key(Key::Char('w'), Modifiers::CTRL).unwrap();
    idle(&mut h);
    rename(&mut h, "sub", "new");
    h.press_key(Key::Char('t'), CTRL_SHIFT).unwrap();
    idle(&mut h);
    assert_eq!(h.app().tab().current, dir.join("new"));
    assert!(h.app().tab().error.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_typed_path_with_dots_opens_the_folder_under_its_plain_path() {
    let dir = fixture("daily-dots");
    let deep = dir.join("sub/deep");
    fs::create_dir(&deep).unwrap();
    let mut h = harness(&dir);
    for (typed, plain) in [
        ("sub//deep/", deep),
        ("..", dir.join("sub")),
        ("./deep/../../", dir.clone()),
        (".", dir.clone()),
    ] {
        submit_path(&mut h, typed);
        let shown = h.app().tab().current.display().to_string();
        assert_eq!(shown, plain.display().to_string(), "{typed}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_result_whose_deletion_is_undone_is_listed_again() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("daily-result-back");
    fs::write(dir.join("sub/a.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("a.txt".to_owned()));
    let results = |count: usize| move |app: &FileManager| app.tab().search.is_some() && app.tab().len() == count;
    wait_for(&mut h, "the results", results(2));
    let file = dir.join("sub/a.txt");
    let row = h.app().tab().entries().position(|e| e.path == file).unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.press_key(Key::Delete, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the result to go", results(1));
    undo(&mut h);
    wait_for(&mut h, "the result to come back", results(2));
    assert_eq!(h.app().tab().selected_paths(), [file]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn enter_on_several_items_opens_each_folder_in_a_tab_and_the_files() {
    let dir = fixture("daily-open-many");
    fs::create_dir(dir.join("two")).unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the tabs", |app| app.tabs.iter().all(|t| !t.loading));
    let shown: Vec<_> = h.app().tabs.iter().map(|t| t.current.clone()).collect();
    assert_eq!(shown, [dir.clone(), dir.join("sub"), dir.join("two")]);
    let launched = crate::spawn::LAUNCHED.take();
    assert_eq!(
        launched.into_iter().map(|(_, path)| path).collect::<Vec<_>>(),
        [dir.join("a.txt")]
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_file_or_folder_is_offered_a_name_that_is_free() {
    let dir = fixture("daily-free-name");
    let mut h = harness(&dir);
    for (start, offered) in [
        (Msg::StartNewFile, ["New file.txt", "New file (1).txt"]),
        (Msg::StartNewFolder, ["New folder", "New folder (1)"]),
    ] {
        for name in offered {
            h.send(start.clone());
            h.settle();
            assert_eq!(h.app().dialog_text, name);
            h.press_key(Key::Enter, Modifiers::NONE).unwrap();
            idle(&mut h);
            assert!(dir.join(name).exists(), "{name}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_of_one_name_in_the_trash_keep_their_name_and_type() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("daily-trash-names");
    let mut h = harness(&dir);
    for text in ["first", "second"] {
        fs::write(dir.join("twice.txt"), text).unwrap();
        h.send(Msg::Refresh);
        idle(&mut h);
        select_by_name(&mut h, "twice.txt");
        h.press_key(Key::Delete, Modifiers::NONE).unwrap();
        idle(&mut h);
    }
    go(&mut h, &mykrut_core::trash_io::trash_files_dir().unwrap());
    // only these two: tests running beside this one have their files in the same can
    let (rows, listed): (Vec<_>, Vec<_>) = (h.app().tab().entries().enumerate())
        .filter(|(_, e)| e.path.to_string_lossy().contains("twice"))
        .map(|(row, e)| (row, (e.name().to_owned(), e.mime)))
        .unzip();
    assert_eq!(listed, vec![("twice.txt".to_owned(), Some("text/plain")); 2]);
    for (row, modifiers) in rows.into_iter().zip([Modifiers::NONE, Modifiers::CTRL]) {
        h.send(Msg::RowDown {
            row,
            modifiers,
            clicks: 1,
            origin: (0.0, 0.0),
            on_item: false,
        });
        h.send(Msg::RowClick(row));
    }
    assert_eq!(h.app().tab().selected_paths().len(), 2);
    h.send(Msg::RestoreSelected);
    wait_for(&mut h, "the refusal", |app| app.error.is_some());
    assert_eq!(
        h.app().error.as_deref(),
        Some("twice.txt: An item with this name already exists")
    );
    fs::remove_dir_all(&dir).unwrap();
}
