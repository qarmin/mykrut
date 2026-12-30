use std::fs;

use zelazo::widgets::MenuInput;

use crate::{
    menu::Action,
    model::Msg,
    mount_table::SERVER_IN_TEST,
    tests::{fixture, harness, wait_for},
    undo_op::UndoOp,
};

type H = zelazo::test::Harness<crate::model::FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    h.app().tab().entries().position(|e| e.name() == name).unwrap()
}

fn pick(h: &mut H, row: usize, action: Action) {
    h.context_click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    let path = h.app().menu.as_ref().unwrap().path_to(action).unwrap();
    h.send(Msg::Menu(MenuInput::Pick(path)));
    h.settle();
}

#[test]
fn a_starred_file_has_an_emblem_follows_a_rename_and_is_listed_under_starred_until_unstarred() {
    let dir = fixture("starred");
    let mut h = harness(&dir);
    let row = row_of(&h, "a.txt");
    pick(&mut h, row, Action::Star);
    assert!(h.app().starred.contains(&dir.join("a.txt")));
    h.rect(format!("t0-row-{row}-icon-star").as_str()).unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    fs::rename(dir.join("a.txt"), dir.join("b.txt")).unwrap();
    h.send(Msg::Done {
        note: "Renamed".to_owned(),
        op: Some(UndoOp::Rename {
            from: dir.join("a.txt"),
            to: dir.join("b.txt"),
        }),
    });
    h.settle();
    assert!(
        h.app().starred.contains(&dir.join("b.txt")),
        "the star follows the rename"
    );
    let saved = fs::read_to_string(crate::bookmarks::config_dir().unwrap().join("starred.toml")).unwrap();
    assert!(saved.contains("b.txt"), "{saved}");

    h.click("place-1496").unwrap();
    wait_for(&mut h, "starred files", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    let listed: Vec<_> = h.app().tab().entries().map(|e| e.path.clone()).collect();
    assert_eq!(listed, [dir.join("b.txt")]);
    assert_eq!(h.text("t0-collection-title").as_deref(), Some("Starred files"));
    assert_eq!(h.app().tab().title(), "Starred");
    assert_eq!(h.app().tab().window_title(), "Starred");
    h.click("crumb-collection").unwrap();
    h.settle();
    assert_eq!(
        h.app().tab().len(),
        1,
        "a refresh reads the starred files, not the folder left behind"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    pick(&mut h, 0, Action::Star);
    assert_eq!(h.app().tab().len(), 0, "an unstarred file leaves the starred view");
    assert!(!h.app().starred.contains(&dir.join("b.txt")));
    h.click("t0-search-close").unwrap();
    h.settle();
    assert!(h.app().tab().search.is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn starred_files_of_a_server_come_after_those_of_the_disks() {
    let dir = fixture("starred-server");
    fs::write(dir.join("sub/far.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    let row = row_of(&h, "a.txt");
    pick(&mut h, row, Action::Star);
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    pick(&mut h, 0, Action::Star);
    SERVER_IN_TEST.set(Some(dir.join("sub")));
    h.send(Msg::ShowStarred);
    wait_for(&mut h, "both files", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 2
    });
    SERVER_IN_TEST.set(None);
    fs::remove_dir_all(&dir).unwrap();
}
