use std::fs;

use zelazo::widgets::MenuInput;

use crate::{
    menu::Action,
    model::Msg,
    tests::{fixture, harness, wait_for},
    undo_op::UndoOp,
};

type H = zelazo::test::Harness<crate::model::FileManager>;

fn names(h: &H) -> Vec<String> {
    h.app().tab().entries().map(|e| e.name().to_owned()).collect()
}

fn pin_entry(h: &mut H, row: usize) -> Option<Vec<usize>> {
    h.context_click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    h.app().menu.as_ref().unwrap().path_to(Action::Pin)
}

fn pick_pin(h: &mut H, row: usize) {
    let path = pin_entry(h, row).unwrap();
    h.send(Msg::Menu(MenuInput::Pick(path)));
    h.settle();
}

#[test]
fn a_pinned_file_is_listed_first_whatever_the_order_follows_a_rename_and_goes_back_when_unpinned() {
    let dir = fixture("pinned");
    fs::write(dir.join("b.txt"), "b").unwrap();
    let mut h = harness(&dir);
    assert_eq!(names(&h), ["sub", "a.txt", "b.txt"]);

    pick_pin(&mut h, 2);
    assert_eq!(names(&h), ["b.txt", "sub", "a.txt"]);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("b.txt")]);
    assert_eq!(h.app().tab().cursor, Some(0), "the cursor stays on the pinned item");
    h.rect("t0-row-0-icon-pin").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::SortBy(crate::listing::SortKey::Name));
    h.settle();
    assert_eq!(names(&h), ["b.txt", "sub", "a.txt"], "descending keeps the pin on top");

    fs::rename(dir.join("b.txt"), dir.join("z.txt")).unwrap();
    h.send(Msg::Done {
        note: "Renamed".to_owned(),
        op: Some(UndoOp::Rename {
            from: dir.join("b.txt"),
            to: dir.join("z.txt"),
        }),
    });
    h.settle();
    assert_eq!(names(&h), ["z.txt", "sub", "a.txt"], "the pin follows the rename");
    let saved = fs::read_to_string(crate::bookmarks::config_dir().unwrap().join(crate::pinned::FILE_NAME)).unwrap();
    assert!(saved.contains("z.txt"), "{saved}");

    pick_pin(&mut h, 0);
    assert!(!h.app().pinned.contains(&dir.join("z.txt")));
    assert_eq!(names(&h), ["sub", "z.txt", "a.txt"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_collection_keeps_its_own_order_and_offers_no_pin() {
    let dir = fixture("pinned-starred");
    fs::write(dir.join("b.txt"), "b").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::Star(true));
    h.click("t0-row-2").unwrap();
    pick_pin(&mut h, 2);
    h.send(Msg::ShowStarred);
    wait_for(&mut h, "starred files", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    assert_eq!(names(&h), ["sub", "a.txt", "b.txt"]);
    assert_eq!(pin_entry(&mut h, 0), None);
    let _ = fs::remove_dir_all(&dir);
}
