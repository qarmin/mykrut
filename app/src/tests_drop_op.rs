use std::fs;

use zelazo::{app::Modifiers, test::Selector};

use crate::{
    model::FileManager,
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
        .unwrap()
}

/// Drags the selected `name` onto folder row `target` with `held` keys down from the first step to the release.
fn drag_holding(h: &mut H, name: &str, target: &str, held: Modifiers) -> String {
    let (file, folder) = (row_of(h, name), row_of(h, target));
    h.click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    let from = h.rect(format!("t0-row-{file}").as_str()).unwrap();
    let to = h.rect(format!("t0-row-{folder}").as_str()).unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.set_modifiers(held);
    h.drag_to(to.x + 40.0, to.y + 5.0).unwrap();
    h.settle();
    let note = format!(
        "{} | {}",
        h.app().status(),
        h.text("drag-ghost-label").unwrap_or_default()
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.release(Selector::Point(to.x + 40.0, to.y + 5.0)).unwrap();
    h.set_modifiers(Modifiers::default());
    h.settle();
    note
}

#[test]
fn ctrl_held_at_the_drop_copies_instead_of_moving() {
    let dir = fixture("drop-ctrl");
    let dest = dir.join("sub");
    let mut h = harness(&dir);
    let note = drag_holding(&mut h, "a.txt", "sub", Modifiers::CTRL);
    assert!(
        note.contains("Copying 1 item") && note.ends_with("| Copy 1 item"),
        "{note}"
    );
    wait_for(&mut h, "copy", |app| {
        app.transfers.is_empty() && dest.join("a.txt").exists()
    });
    assert!(dir.join("a.txt").exists(), "a copy keeps the source");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_and_shift_held_at_the_drop_make_a_link_in_the_folder() {
    let dir = fixture("drop-link");
    let link = dir.join("sub/Link to a.txt");
    let mut h = harness(&dir);
    let both = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    let note = drag_holding(&mut h, "a.txt", "sub", both);
    assert!(
        note.contains("Linking 1 item") && note.ends_with("| Link 1 item"),
        "{note}"
    );
    wait_for(&mut h, "link", |_| link.symlink_metadata().is_ok());
    assert_eq!(fs::read_link(&link).unwrap(), dir.join("a.txt"));
    assert!(dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}
