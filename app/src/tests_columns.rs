use std::os::unix::fs::PermissionsExt;

use zelazo::ir::CheckState;

use crate::{
    columns::Column,
    listing::SortKey,
    menu::Action,
    model::Msg,
    tests::{fixture, harness},
};

fn row_of(h: &zelazo::test::Harness<crate::model::FileManager>, name: &str) -> usize {
    h.app().tab().entries().position(|e| e.name() == name).unwrap()
}

fn menu_position(column: Column) -> usize {
    Column::ALL.iter().position(|&c| c == column).unwrap()
}

#[test]
fn created_and_accessed_columns_show_dates_and_sort_by_them() {
    let dir = fixture("columns-times");
    let day = std::time::Duration::from_hours(24);
    let now = std::time::SystemTime::now();
    for (name, days_ago) in [("old.txt", 30), ("new.txt", 1)] {
        let file = std::fs::File::create(dir.join(name)).unwrap();
        file.set_times(std::fs::FileTimes::new().set_accessed(now - day * days_ago))
            .unwrap();
    }
    let mut h = harness(&dir);
    h.send(Msg::SetColumn(Column::Created, true));
    h.send(Msg::SetColumn(Column::Accessed, true));
    h.settle();
    let shown: Vec<Column> = h.app().visible_columns();
    let at = |c: Column| shown.iter().position(|&s| s == c).unwrap();
    assert!(at(Column::Modified) < at(Column::Created) && at(Column::Created) < at(Column::Accessed));
    let old = row_of(&h, "old.txt");
    let created = h.text(&format!("t0-row-{old}-created")).unwrap();
    let birth = h.app().tab().entry(old).unwrap().created;
    assert_eq!(created == "-", birth.is_none(), "{created}");
    assert!(h.text(&format!("t0-row-{old}-accessed")).is_some_and(|t| !t.is_empty()));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(format!("t0-sort-{}", SortKey::Accessed.index()).as_str())
        .unwrap();
    h.settle();
    assert_eq!(h.app().tab().sort.key, SortKey::Accessed);
    let files: Vec<String> = h
        .app()
        .tab()
        .entries()
        .filter(|e| e.name().ends_with(".txt") && e.name() != "a.txt")
        .map(|e| e.name().to_owned())
        .collect();
    assert_eq!(files, ["old.txt", "new.txt"], "accessed 30 days ago before yesterday");
    h.click(format!("t0-sort-{}", SortKey::Created.index()).as_str())
        .unwrap();
    h.settle();
    assert_eq!(h.app().tab().sort.key, SortKey::Created);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_header_menu_shows_the_owner_and_permissions_columns_which_sort() {
    let dir = fixture("columns-more");
    std::fs::write(dir.join("b.sh"), b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(dir.join("b.sh"), std::fs::Permissions::from_mode(0o750)).unwrap();
    std::fs::set_permissions(dir.join("a.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let mut h = harness(&dir);
    h.rect("t0-row-0-permissions").unwrap_err();

    h.context_click("t0-sort-2").unwrap();
    h.settle();
    let menu = h.app().menu.clone().expect("the header menu opened");
    assert_eq!(menu.actions, Column::ALL.map(Action::ToggleColumn).to_vec());
    assert_eq!(h.text("context-menu-item-0-label").as_deref(), Some("Hide Size column"));
    assert_eq!(
        h.text(&format!(
            "context-menu-item-{}-label",
            menu_position(Column::Permissions)
        ))
        .as_deref(),
        Some("Show Permissions column")
    );
    h.send(Msg::MenuPick(menu_position(Column::Permissions)));
    h.settle();
    assert!(h.app().column_shown(Column::Permissions));
    h.send(Msg::SetColumn(Column::Owner, true));
    h.settle();

    let script = row_of(&h, "b.sh");
    assert_eq!(
        h.text(&format!("t0-row-{script}-permissions")).as_deref(),
        Some("-rwxr-x---")
    );
    let folder = row_of(&h, "sub");
    let folder_text = h.text(&format!("t0-row-{folder}-permissions")).unwrap();
    assert!(folder_text.starts_with('d'), "{folder_text}");
    // SAFETY: getuid cannot fail and touches no memory.
    let uid = unsafe { libc::getuid() };
    let owner = mykrut_core::uid_map::user_name(uid).unwrap_or_else(|| uid.to_string());
    assert_eq!(h.text(&format!("t0-row-{script}-owner")), Some(owner));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(format!("t0-sort-{}", SortKey::Permissions.index()).as_str())
        .unwrap();
    h.settle();
    assert_eq!(h.app().tab().sort.key, SortKey::Permissions);
    let files: Vec<String> = h
        .app()
        .tab()
        .entries()
        .filter(|e| !e.is_dir())
        .map(|e| e.name().to_owned())
        .collect();
    assert_eq!(files, ["a.txt", "b.sh"], "0644 before 0750");

    h.context_click("t0-sort-0").unwrap();
    h.settle();
    h.send(Msg::MenuPick(menu_position(Column::Permissions)));
    h.settle();
    h.rect(format!("t0-row-{script}-permissions").as_str()).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_split_pane_draws_only_the_size_and_date_columns() {
    let dir = fixture("columns-split");
    let mut h = harness(&dir);
    h.send(Msg::SetColumn(Column::Group, true));
    h.settle();
    h.rect("t0-row-0-group").unwrap();
    h.send(Msg::ToggleSplit);
    h.settle();
    h.rect("t0-row-0-group").unwrap_err();
    h.rect("t0-row-0-modified").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_star_column_toggles_the_star_of_its_row_and_leaves_the_selection_alone() {
    let dir = fixture("columns-star");
    let mut h = harness(&dir);
    h.send(Msg::SetColumn(Column::Starred, true));
    h.settle();
    let row = row_of(&h, "a.txt");
    let other = row_of(&h, "sub");
    h.click(format!("t0-row-{other}").as_str()).unwrap();
    h.settle();
    let cell = format!("t0-row-{row}-starred");
    assert_eq!(h.state(cell.as_str()).unwrap().checked, Some(CheckState::Off));

    h.click(cell.as_str()).unwrap();
    h.settle();
    assert!(h.app().starred.contains(&dir.join("a.txt")));
    assert_eq!(
        h.app().tab().selected_paths(),
        [dir.join("sub")],
        "the click on the star selects nothing"
    );
    assert_eq!(h.state(cell.as_str()).unwrap().checked, Some(CheckState::On));
    h.rect(format!("t0-row-{row}-icon-star").as_str()).unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(cell.as_str()).unwrap();
    h.settle();
    assert!(!h.app().starred.contains(&dir.join("a.txt")));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_star_header_sorts_the_starred_items_first_and_a_new_star_moves_its_row() {
    let dir = fixture("columns-star-sort");
    std::fs::write(dir.join("b.txt"), b"b").unwrap();
    std::fs::write(dir.join("c.txt"), b"c").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetColumn(Column::Starred, true));
    h.send(Msg::StarPath(dir.join("c.txt"), true));
    h.settle();
    let names = |h: &zelazo::test::Harness<crate::model::FileManager>| -> Vec<String> {
        h.app().tab().entries().map(|e| e.name().to_owned()).collect()
    };
    let header = format!("t0-sort-{}", SortKey::Starred.index());
    h.click(header.as_str()).unwrap();
    h.settle();
    assert_eq!(names(&h), ["sub", "c.txt", "a.txt", "b.txt"]);
    h.rect(format!("{header}-arrow").as_str()).unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::StarPath(dir.join("b.txt"), true));
    h.settle();
    assert_eq!(names(&h), ["sub", "b.txt", "c.txt", "a.txt"]);

    h.click(header.as_str()).unwrap();
    h.settle();
    assert_eq!(names(&h), ["sub", "a.txt", "b.txt", "c.txt"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
