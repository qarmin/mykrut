//! Undo of copies and moves that met files already there: it takes back what the step brought and nothing else.

use std::{
    fs,
    path::{Path, PathBuf},
};

use zelazo::test::Harness;

use crate::{
    model::{FileManager, Msg},
    tests::{harness, harness_with, wait_for},
    tests_ops::{dir_with_dest, go, select_by_name},
    undo_op::UndoOp,
};

type H = Harness<FileManager>;

/// Copies or cuts `name` in `dir` and pastes it into `dest`, where it meets an item of the same name.
fn paste_onto(h: &mut H, name: &str, take: Msg, dest: &Path, answer: &str) {
    select_by_name(h, name);
    h.send(take);
    go(h, dest);
    h.send(Msg::Paste);
    wait_for(h, "the question", |app| app.conflicting().is_some());
    h.settle();
    h.click(answer).unwrap();
    done(h);
}

fn done(h: &mut H) {
    wait_for(h, "the transfer", |app| app.transfers.is_empty() && !app.tab().loading);
    h.settle();
}

fn undo(h: &mut H) {
    let before = (h.app().undo_stack.len(), h.app().error.is_some());
    h.send(Msg::Undo);
    wait_for(h, "undo", |app| {
        !app.tab().loading && (app.undo_stack.len(), app.error.is_some()) != before
    });
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// `photos` with `sub/new.jpg` and `new.jpg`, and a `photos` in the destination that holds `sub/old.jpg` and `old.jpg`.
fn albums(name: &str) -> (PathBuf, PathBuf) {
    let (dir, dest) = dir_with_dest(name);
    for (root, file) in [(&dir, "new.jpg"), (&dest, "old.jpg")] {
        fs::create_dir_all(root.join("photos/sub")).unwrap();
        fs::write(root.join("photos").join(file), file).unwrap();
        fs::write(root.join("photos/sub").join(file), file).unwrap();
    }
    (dir, dest)
}

#[test]
fn undoing_a_merged_copy_leaves_what_the_folder_held_before() {
    let (dir, dest) = albums("undo-merge-copy");
    let mut h = harness(&dir);
    paste_onto(&mut h, "photos", Msg::Copy, &dest, "conflict-replace");
    assert_eq!(read(dest.join("photos/sub/new.jpg")), "new.jpg");
    undo(&mut h);
    for kept in ["photos/old.jpg", "photos/sub/old.jpg"] {
        assert_eq!(read(dest.join(kept)), "old.jpg", "{kept}");
    }
    assert!(!dest.join("photos/new.jpg").exists() && !dest.join("photos/sub/new.jpg").exists());
    h.send(Msg::Redo);
    wait_for(&mut h, "redo", |app| !app.undo_stack.is_empty());
    assert_eq!(read(dest.join("photos/sub/new.jpg")), "new.jpg");
    assert_eq!(read(dest.join("photos/sub/old.jpg")), "old.jpg");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn undoing_a_merged_move_takes_back_only_the_files_that_came() {
    let (dir, dest) = albums("undo-merge-move");
    let mut h = harness(&dir);
    paste_onto(&mut h, "photos", Msg::Cut, &dest, "conflict-replace");
    assert!(!dir.join("photos").exists());
    undo(&mut h);
    for (root, file) in [(&dir, "new.jpg"), (&dest, "old.jpg")] {
        for folder in ["photos", "photos/sub"] {
            let names: Vec<_> = fs::read_dir(root.join(folder))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|name| name != "sub")
                .collect();
            assert_eq!(names, [file], "{folder}");
        }
    }
    h.send(Msg::Redo);
    wait_for(&mut h, "redo", |app| !app.undo_stack.is_empty());
    assert!(!dir.join("photos").exists(), "the emptied folder goes again");
    assert_eq!(read(dest.join("photos/sub/new.jpg")), "new.jpg");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn undoing_a_copy_that_replaced_a_file_keeps_the_new_one_and_says_so() {
    let (dir, dest) = dir_with_dest("undo-replace");
    fs::write(dest.join("a.txt"), "old").unwrap();
    let mut h = harness(&dir);
    paste_onto(&mut h, "a.txt", Msg::Copy, &dest, "conflict-replace");
    assert_eq!(read(dest.join("a.txt")), "hello");
    undo(&mut h);
    assert_eq!(read(dest.join("a.txt")), "hello", "nothing else is left of the two");
    let status = h.app().status();
    assert!(status.contains("cannot be brought back"), "{status}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_cannot_go_back_holds_up_neither_the_others_nor_the_older_steps() {
    let (dir, dest) = dir_with_dest("undo-partial");
    let other = dir.join("other");
    fs::create_dir(&other).unwrap();
    for name in ["b.txt", "c.txt"] {
        fs::write(other.join(name), name).unwrap();
    }
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Cut);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    done(&mut h);
    go(&mut h, &other);
    h.send(Msg::SelectAll);
    h.send(Msg::Cut);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    done(&mut h);
    fs::write(other.join("b.txt"), "in the way").unwrap();
    undo(&mut h);
    assert_eq!(read(other.join("c.txt")), "c.txt");
    assert_eq!(read(dest.join("b.txt")), "b.txt");
    assert!(h.app().error.is_some());
    h.send(Msg::Refresh);
    undo(&mut h);
    assert_eq!(read(other.join("b.txt")), "in the way");
    h.send(Msg::Refresh);
    undo(&mut h);
    wait_for(&mut h, "the older step", |_| dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn replace_all_said_about_a_file_does_not_throw_a_folder_away() {
    let (dir, dest) = dir_with_dest("replace-all-folder");
    for name in ["m.txt", "n"] {
        fs::write(dir.join(name), name).unwrap();
    }
    fs::write(dest.join("m.txt"), "old").unwrap();
    fs::create_dir(dest.join("n")).unwrap();
    fs::write(dest.join("n/precious.txt"), "precious").unwrap();
    let mut h = harness(&dir);
    for (name, keys) in [
        ("m.txt", zelazo::app::Modifiers::NONE),
        ("n", zelazo::app::Modifiers::CTRL),
    ] {
        let row = h.app().tab().entries().position(|e| e.name() == name).unwrap();
        h.click_with(format!("t0-row-{row}").as_str(), keys).unwrap();
    }
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "the question", |app| app.conflicting().is_some());
    h.settle();
    h.click("conflict-for-all").unwrap();
    h.settle();
    h.click("conflict-replace").unwrap();
    wait_for(&mut h, "the end or a question", |app| {
        app.transfers.is_empty() || app.conflicting().is_some()
    });
    h.settle();
    assert_eq!(read(dest.join("n/precious.txt")), "precious");
    h.click("conflict-skip").unwrap();
    done(&mut h);
    assert_eq!(read(dest.join("m.txt")), "m.txt");
    assert_eq!(read(dest.join("n/precious.txt")), "precious");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn undo_pressed_twice_waits_for_the_first_step() {
    let (dir, _) = dir_with_dest("undo-twice");
    let [a, b, c] = ["a", "b", "c"].map(|name| dir.join(name));
    fs::write(&c, "renamed twice").unwrap();
    let rename = |from: &PathBuf, to: &PathBuf| UndoOp::Rename {
        from: from.clone(),
        to: to.clone(),
    };
    let (first, second) = (rename(&a, &b), rename(&b, &c));
    let mut h = harness_with(&dir, |app| {
        app.undo_stack = vec![first.clone(), second.clone()];
        drop(app.apply(Msg::Undo));
        drop(app.apply(Msg::Undo));
        assert_eq!(app.undo_stack, [first]);
    });
    h.send(Msg::UndoDone {
        turned: second.undo(),
        undone: true,
    });
    wait_for(&mut h, "both steps", |app| app.redo_stack.len() == 2);
    assert_eq!(read(a), "renamed twice");
    assert!(h.app().error.is_none(), "{:?}", h.app().error);
    fs::remove_dir_all(&dir).unwrap();
}
