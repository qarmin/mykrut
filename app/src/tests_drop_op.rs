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
        note.contains("Copying 1 item") && note.ends_with("| Copy a.txt"),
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
        note.contains("Linking 1 item") && note.ends_with("| Link a.txt"),
        "{note}"
    );
    wait_for(&mut h, "link", |_| link.symlink_metadata().is_ok());
    assert_eq!(fs::read_link(&link).unwrap(), dir.join("a.txt"));
    assert!(dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn alt_held_at_the_drop_asks_in_a_menu_at_the_pointer_and_the_pick_acts() {
    let dir = fixture("drop-ask");
    fs::write(dir.join("b.txt"), b"b").unwrap();
    let dest = dir.join("sub");
    let mut h = harness(&dir);
    let folder = row_of(&h, "sub");
    let to = h.rect(format!("t0-row-{folder}").as_str()).unwrap();
    let note = drag_holding(&mut h, "a.txt", "sub", Modifiers::ALT);
    assert!(
        note.contains("release to choose") && note.ends_with("| Choose for a.txt"),
        "{note}"
    );
    let menu = h.rect("context-menu").unwrap();
    assert!(
        (menu.x - (to.x + 40.0)).abs() < 2.0 && (menu.y - (to.y + 5.0)).abs() < 2.0,
        "{menu:?} opens where the files were released, {to:?}"
    );
    assert_eq!(h.text("context-menu-item-1-label").as_deref(), Some("Move here"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert!(dir.join("a.txt").exists(), "nothing happens before a pick");
    h.click("context-menu-item-1").unwrap();
    wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dest.join("a.txt").exists()
    });
    assert!(!dir.join("a.txt").exists());

    drag_holding(&mut h, "b.txt", "sub", Modifiers::ALT);
    h.click("context-menu-item-3").unwrap();
    h.settle();
    assert!(h.app().menu.is_none());
    assert!(
        dir.join("b.txt").exists() && !dest.join("b.txt").exists(),
        "Cancel leaves the files"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_dragged_link_is_on_the_disk_it_lies_on_not_on_that_of_its_target() {
    let dir = crate::tests::fixture("drop-link-device");
    let link = dir.join("link-to-proc");
    std::os::unix::fs::symlink("/proc", &link).unwrap();
    let here = dir.join("a.txt");
    let same = |paths: &[&std::path::Path]| {
        let paths: Vec<_> = paths.iter().map(|p| p.to_path_buf()).collect();
        crate::place_drop::same_device(&paths, &dir.join("sub"))
    };
    assert!(same(&[&link]));
    assert!(same(&[&here, &link]));
    assert!(
        !same(&[&here, std::path::Path::new("/proc/version")]),
        "a move needs all of them here"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
