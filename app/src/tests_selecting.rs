//! Ranges, typed names, the icon view and menus of empty space: small steps of selecting that have to match Nemo.

use std::{fs, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    model::{FileManager, Msg},
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
};

type H = Harness<FileManager>;

const FILES: usize = 10;

fn numbered(name: &str) -> std::path::PathBuf {
    let dir = fixture(name);
    for old in fs::read_dir(&dir).unwrap().flatten() {
        let _ = fs::remove_dir_all(old.path());
        let _ = fs::remove_file(old.path());
    }
    for i in 0..FILES {
        fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
    }
    dir
}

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

fn go(h: &mut H, path: &Path) {
    h.send(Msg::Go(path.to_path_buf()));
    wait_for(h, "listed", |app| !app.tab().loading);
    h.settle();
}

#[test]
fn the_first_range_in_a_folder_starts_where_the_first_shift_press_was() {
    let dir = numbered("range-first");
    let mut h = harness(&dir);
    let shift_click = |h: &mut H, row: usize| {
        h.click_with(format!("t0-row-{row}").as_str(), Modifiers::SHIFT)
            .unwrap();
        h.settle();
    };
    shift_click(&mut h, 2);
    shift_click(&mut h, 4);
    assert_eq!(selected(&h), ["f2.txt", "f3.txt", "f4.txt"]);
    let other = numbered("range-keys");
    go(&mut h, &other);
    key(&mut h, Key::Down, Modifiers::SHIFT);
    key(&mut h, Key::Down, Modifiers::SHIFT);
    assert_eq!(selected(&h), ["f0.txt", "f1.txt"]);
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn a_typed_name_ends_when_a_folder_is_opened() {
    let dir = numbered("typing-ends");
    let inside = dir.join("docs");
    fs::create_dir(&inside).unwrap();
    for name in ["dop.txt", "pear.txt"] {
        fs::write(inside.join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    for c in "do".chars() {
        key(&mut h, Key::Char(c), Modifiers::NONE);
    }
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "opened", |app| {
        !app.tab().loading && app.tab().current == inside
    });
    h.settle();
    key(&mut h, Key::Char('p'), Modifiers::NONE);
    assert_eq!(selected(&h), ["pear.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn up_and_down_in_the_icon_view_stay_in_their_column_at_the_edges() {
    let dir = numbered("grid-edges");
    let mut h = harness(&dir);
    h.send(Msg::SetViewMode(ViewMode::Grid));
    h.settle();
    key(&mut h, Key::Home, Modifiers::NONE);
    key(&mut h, Key::Right, Modifiers::NONE);
    key(&mut h, Key::Right, Modifiers::NONE);
    key(&mut h, Key::Up, Modifiers::NONE);
    assert_eq!(h.app().tab().cursor, Some(2), "Up in the first row");
    key(&mut h, Key::End, Modifiers::NONE);
    key(&mut h, Key::Left, Modifiers::NONE);
    key(&mut h, Key::Down, Modifiers::NONE);
    assert_eq!(h.app().tab().cursor, Some(FILES - 2), "Down in the last row");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_right_click_on_empty_space_drops_the_selection_so_the_menu_is_that_of_the_folder() {
    let dir = numbered("empty-menu");
    let mut h = harness(&dir);
    key(&mut h, Key::Down, Modifiers::NONE);
    assert_eq!(selected(&h), ["f0.txt"]);
    h.send(Msg::OpenMenu(500.0, 500.0, None));
    h.settle();
    assert!(h.app().menu.is_some());
    assert_eq!(selected(&h), Vec::<String>::new());
    fs::remove_dir_all(&dir).unwrap();
}
