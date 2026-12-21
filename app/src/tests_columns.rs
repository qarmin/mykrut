use std::os::unix::fs::PermissionsExt;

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
        h.text("context-menu-item-3-label").as_deref(),
        Some("Show Permissions column")
    );
    h.send(Msg::MenuPick(Column::Permissions.index()));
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
    h.send(Msg::MenuPick(Column::Permissions.index()));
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
