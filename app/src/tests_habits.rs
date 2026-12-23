//! What a user of other file managers expects without thinking: what is selected and in sight after each everyday action.

use std::fs;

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

fn selected(h: &H) -> Vec<String> {
    let tab = h.app().tab();
    tab.entries()
        .filter(|e| tab.selected.contains(&e.path))
        .map(|e| e.name().to_owned())
        .collect()
}

fn key(h: &mut H, key: Key, modifiers: Modifiers) {
    h.press_key(key, modifiers).unwrap();
    h.settle();
}

fn write(h: &mut H, text: &str) {
    for c in text.chars() {
        key(h, if c == ' ' { Key::Space } else { Key::Char(c) }, Modifiers::NONE);
    }
}

fn idle(h: &mut H) {
    wait_for(h, "the end of the work", |app| {
        app.transfers.is_empty() && !app.tab().loading
    });
    h.settle();
}

/// Whether the row of `name` lies between the header and the status bar.
fn in_sight(h: &mut H, name: &str) -> bool {
    let Some(row) = h.app().tab().entries().position(|e| e.name() == name) else {
        return false;
    };
    let Ok(rect) = h.rect(format!("t0-row-{row}").as_str()) else {
        return false;
    };
    let bar = h.rect("status-bar").unwrap();
    rect.y + rect.height <= bar.y + 0.5
}

fn many(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    for i in 0..60 {
        fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
    }
    dir
}

const CTRL_SHIFT: Modifiers = Modifiers {
    ctrl: true,
    shift: true,
    ..Modifiers::NONE
};

#[test]
fn what_an_operation_made_is_selected_and_in_sight() {
    let dir = many("habits-made");
    fs::write(dir.join("sub/zz-far.txt"), b"x").unwrap();
    let mut h = harness(&dir);

    key(&mut h, Key::Char('n'), CTRL_SHIFT);
    write(&mut h, "zz new");
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait_for(&mut h, "the folder", |app| {
        app.tab().entries().any(|e| e.name() == "zz new")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["zz new"]);

    key(&mut h, Key::Char('n'), Modifiers::CTRL);
    write(&mut h, "zz file");
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait_for(&mut h, "the file", |app| {
        app.tab().entries().any(|e| e.name() == "zz file.txt")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["zz file.txt"]);
    assert!(in_sight(&mut h, "zz file.txt"));

    select_by_name(&mut h, "f02.txt");
    key(&mut h, Key::F(2), Modifiers::NONE);
    write(&mut h, "zzzz");
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait_for(&mut h, "the new name", |app| {
        app.tab().entries().any(|e| e.name() == "zzzz.txt")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["zzzz.txt"]);
    assert!(in_sight(&mut h, "zzzz.txt"));
    key(&mut h, Key::Char('z'), Modifiers::CTRL);
    wait_for(&mut h, "the old name", |app| {
        app.tab().entries().any(|e| e.name() == "f02.txt")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["f02.txt"], "undoing a rename selects the item too");
    assert!(in_sight(&mut h, "f02.txt"));

    go(&mut h, &dir.join("sub"));
    select_by_name(&mut h, "zz-far.txt");
    key(&mut h, Key::Char('c'), Modifiers::CTRL);
    go(&mut h, &dir);
    key(&mut h, Key::Char('v'), Modifiers::CTRL);
    wait_for(&mut h, "the copy", |app| {
        app.tab().entries().any(|e| e.name() == "zz-far.txt")
    });
    idle(&mut h);
    assert_eq!(
        selected(&h),
        ["zz-far.txt"],
        "the pasted file, not the folder it came from"
    );
    assert!(in_sight(&mut h, "zz-far.txt"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_operation_that_ends_later_leaves_what_was_selected_meanwhile() {
    let dir = many("habits-meanwhile");
    let mut h = harness(&dir);
    select_by_name(&mut h, "f03.txt");
    let from = dir.join("f03.txt");
    let to = dir.join("moved.txt");
    fs::rename(&from, &to).unwrap();
    h.send(Msg::ShowHidden(false));
    // a rename of another item was confirmed, then this one was picked, like Tab in the rename popover does
    select_by_name(&mut h, "f05.txt");
    h.send(Msg::Done {
        note: String::new(),
        op: Some(crate::undo_op::UndoOp::Rename { from, to }),
    });
    idle(&mut h);
    assert!(h.app().tab().entries().any(|e| e.name() == "moved.txt"));
    assert_eq!(selected(&h), ["f05.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deleting_goes_on_with_the_next_item() {
    let dir = many("habits-delete");
    let mut h = harness(&dir);
    select_by_name(&mut h, "f10.txt");
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    key(&mut h, Key::Delete, Modifiers::NONE);
    wait_for(&mut h, "the trash", |app| {
        !app.tab().entries().any(|e| e.name() == "f11.txt")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["f12.txt"]);
    key(&mut h, Key::Down, Modifiers::NONE);
    assert_eq!(selected(&h), ["f13.txt"], "the arrows go on from there");

    key(&mut h, Key::Delete, Modifiers::SHIFT);
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "the delete", |app| {
        app.deleting.is_empty() && !app.tab().entries().any(|e| e.name() == "f13.txt")
    });
    idle(&mut h);
    assert_eq!(selected(&h), ["f14.txt"]);

    key(&mut h, Key::End, Modifiers::NONE);
    assert_eq!(selected(&h), ["f59.txt"]);
    key(&mut h, Key::Delete, Modifiers::NONE);
    wait_for(&mut h, "the trash", |app| {
        !app.tab().entries().any(|e| e.name() == "f59.txt")
    });
    idle(&mut h);
    assert_eq!(
        selected(&h),
        ["f58.txt"],
        "the last one goes, the one before it is next"
    );
    assert!(in_sight(&mut h, "f58.txt"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reload_or_another_order_keeps_the_current_item() {
    let dir = many("habits-reload");
    let mut h = harness(&dir);
    select_by_name(&mut h, "f20.txt");
    fs::remove_file(dir.join("f05.txt")).unwrap();
    key(&mut h, Key::F(5), Modifiers::NONE);
    idle(&mut h);
    assert_eq!(selected(&h), ["f20.txt"]);
    key(&mut h, Key::Down, Modifiers::NONE);
    assert_eq!(selected(&h), ["f21.txt"], "the arrows go on from it, not from the top");

    fs::remove_file(dir.join("f21.txt")).unwrap();
    key(&mut h, Key::F(5), Modifiers::NONE);
    idle(&mut h);
    assert!(
        selected(&h).is_empty(),
        "what another program removed selects nothing else"
    );
    key(&mut h, Key::Up, Modifiers::NONE);
    assert_eq!(selected(&h), ["f20.txt"], "but its place is kept");

    h.send(Msg::SortBy(crate::listing::SortKey::Name));
    h.settle();
    assert_eq!(selected(&h), ["f20.txt"]);
    assert!(in_sight(&mut h, "f20.txt"));
    key(&mut h, Key::Down, Modifiers::NONE);
    assert_eq!(selected(&h), ["f19.txt"], "names run backwards now");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reload_of_a_streamed_folder_keeps_the_selection_past_its_head() {
    let dir = fixture("habits-big");
    for i in 0..3000 {
        fs::write(dir.join(format!("g{i:04}.txt")), b"").unwrap();
    }
    let mut h = harness(&dir);
    wait_for(&mut h, "the whole folder", |app| {
        !app.tab().loading && app.tab().len() == 3002
    });
    let names = ["g0001.txt", "g1500.txt", "g2999.txt"];
    for name in names {
        let row = h.app().tab().entries().position(|e| e.name() == name).unwrap();
        h.send(Msg::RowDown {
            row,
            modifiers: Modifiers::CTRL,
            clicks: 1,
            origin: (0.0, 0.0),
            on_item: false,
        });
    }
    h.settle();
    key(&mut h, Key::F(5), Modifiers::NONE);
    idle(&mut h);
    assert_eq!(selected(&h), names);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn down_or_enter_in_the_search_field_goes_to_the_results() {
    let dir = many("habits-search");
    let mut h = harness(&dir);
    for go_down in [Key::Down, Key::Enter] {
        key(&mut h, Key::Char('f'), Modifiers::CTRL);
        write(&mut h, "f4");
        wait_for(&mut h, "the results", |app| app.tab().len() == 10);
        h.settle();
        key(&mut h, go_down, Modifiers::NONE);
        assert_eq!(selected(&h).len(), 1);
        let first = selected(&h);
        key(&mut h, Key::Down, Modifiers::NONE);
        assert_eq!(selected(&h).len(), 1);
        assert_ne!(selected(&h), first, "the arrows move among the results");
        let second = selected(&h);
        key(&mut h, Key::Escape, Modifiers::NONE);
        idle(&mut h);
        assert!(h.app().tab().search.is_none());
        assert_eq!(selected(&h), second, "a result of this folder stays selected in it");
        assert!(in_sight(&mut h, &second[0]));
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn back_and_forward_select_the_item_a_folder_was_left_at() {
    let dir = many("habits-back");
    fs::create_dir(dir.join("elsewhere")).unwrap();
    let mut h = harness(&dir);
    key(&mut h, Key::End, Modifiers::NONE);
    assert_eq!(selected(&h), ["f59.txt"]);
    go(&mut h, &dir.join("elsewhere"));
    key(&mut h, Key::Left, Modifiers::ALT);
    idle(&mut h);
    assert_eq!(selected(&h), ["f59.txt"], "not the folder it came from");
    assert!(in_sight(&mut h, "f59.txt"));

    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::Right, Modifiers::ALT);
    idle(&mut h);
    key(&mut h, Key::Backspace, Modifiers::NONE);
    idle(&mut h);
    assert_eq!(selected(&h), ["elsewhere"], "going up selects the folder left");
    fs::remove_dir_all(&dir).unwrap();
}
