use std::{fs, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

fn select_by_name(h: &mut Harness<FileManager>, name: &str) {
    let row = h
        .app()
        .tab()
        .entries()
        .position(|e| e.name() == name)
        .expect("entry exists");
    h.send(Msg::RowDown {
        row,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    h.settle();
}

fn dir_with_dest(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = fixture(name);
    let dest = dir.join("sub");
    (dir, dest)
}

fn go(h: &mut Harness<FileManager>, path: &Path) {
    h.send(Msg::Go(path.to_path_buf()));
    h.settle();
    wait_for(h, "listing", |app| !app.tab().loading);
}

#[test]
fn copy_and_paste_into_another_folder() {
    let (dir, dest) = dir_with_dest("copy");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
    go(&mut h, &dest);
    h.press_key(Key::Char('v'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "copy", |app| app.transfer.is_none() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    assert!(dir.join("a.txt").exists());
    assert!(h.app().status().contains("Copied 1"), "{}", h.app().status());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cut_and_paste_moves_the_file() {
    let (dir, dest) = dir_with_dest("cut");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Char('x'), Modifiers::CTRL).unwrap();
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "move", |app| app.transfer.is_none() && !app.tab().loading);
    assert!(dest.join("a.txt").exists());
    assert!(!dir.join("a.txt").exists());
    assert!(h.app().clipboard.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pasting_into_the_same_folder_keeps_both() {
    let dir = fixture("same");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    h.send(Msg::Paste);
    wait_for(&mut h, "copy", |app| app.transfer.is_none() && !app.tab().loading);
    let names: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn conflict_dialog_replaces_or_skips() {
    let (dir, dest) = dir_with_dest("conflict");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| {
        app.transfer.as_ref().is_some_and(|t| t.conflict.is_some())
    });
    h.click("conflict-skip").unwrap();
    wait_for(&mut h, "done", |app| app.transfer.is_none() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");

    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| {
        app.transfer.as_ref().is_some_and(|t| t.conflict.is_some())
    });
    h.click("conflict-replace").unwrap();
    wait_for(&mut h, "done", |app| app.transfer.is_none() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancelling_a_conflict_aborts_the_batch() {
    let (dir, dest) = dir_with_dest("cancel");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| {
        app.transfer.as_ref().is_some_and(|t| t.conflict.is_some())
    });
    h.click("conflict-cancel").unwrap();
    wait_for(&mut h, "done", |app| app.transfer.is_none() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn arrow_keys_move_the_selection_and_home_end_jump() {
    let dir = fixture("keys");
    for i in 0..40 {
        fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
    }
    let mut h = harness(&dir);
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(0));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(1));
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().tab().selected.len(), 2);
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    let last = h.app().tab().len() - 1;
    assert_eq!(h.app().tab().cursor, Some(last));
    assert_eq!(h.app().tab().selected.len(), 1);
    h.press_key(Key::Home, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(0));
    h.press_key(Key::PageDown, Modifiers::NONE).unwrap();
    assert!(h.app().tab().cursor.unwrap() > 3);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn type_ahead_jumps_to_a_matching_name() {
    let dir = fixture("ahead");
    fs::write(dir.join("zebra.txt"), b"x").unwrap();
    fs::write(dir.join("mango.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('m'), Modifiers::NONE).unwrap();
    let row = h.app().tab().cursor.unwrap();
    assert_eq!(h.app().tab().entry(row).unwrap().name(), "mango.txt");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn permanent_delete_asks_first() {
    let dir = fixture("delete");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    assert!(dir.join("a.txt").exists());
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "delete", |app| {
        !app.tab().loading && app.dialog.is_none() && !app.tab().entries().any(|e| e.name() == "a.txt")
    });
    assert!(!dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn breadcrumb_click_navigates() {
    let (dir, dest) = dir_with_dest("crumbs");
    let mut h = harness(&dir);
    go(&mut h, &dest);
    let parent_depth = dir.components().count() - 1;
    h.click(format!("crumb-{parent_depth}").as_str()).unwrap();
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tabs_keep_their_own_folder_and_selection() {
    let (dir, dest) = dir_with_dest("tabs");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.press_key(Key::Char('t'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "second tab", |app| app.tabs.len() == 2 && !app.tab().loading);
    assert_eq!(h.app().active, 1);
    assert!(h.app().tab().selected.is_empty());
    go(&mut h, &dest);
    h.click("tab-0").unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    assert_eq!(h.app().tab().selected.len(), 1);
    h.press_key(Key::Tab, Modifiers::CTRL).unwrap();
    assert_eq!(h.app().tab().current, dest);
    h.click("tab-1-close").unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 1);
    assert_eq!(h.app().tab().current, dir);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_stale_listing_from_a_closed_tab_is_ignored() {
    let dir = fixture("stale");
    let mut h = harness(&dir);
    let stale = Msg::Listed {
        tab: 99,
        token: 1,
        result: Ok(std::sync::Arc::new(Vec::new())),
        free_space: None,
    };
    h.send(stale);
    h.settle();
    assert_eq!(h.app().tab().len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_listing_with_an_outdated_token_does_not_replace_the_current_one() {
    let dir = fixture("stale-token");
    let mut h = harness(&dir);
    let (id, token) = (h.app().tab().id, h.app().tab().listing_token);
    h.send(Msg::Listed {
        tab: id,
        token: token.wrapping_sub(1),
        result: Ok(std::sync::Arc::new(Vec::new())),
        free_space: None,
    });
    h.settle();
    assert_eq!(h.app().tab().len(), 2);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_head_of_a_big_listing_shows_while_loading_and_is_ignored_afterwards() {
    let dir = fixture("head");
    let mut h = harness(&dir);
    let entry = h.app().tab().entries().next().unwrap().clone();
    let (id, token) = (h.app().tab().id, h.app().tab().listing_token);
    let head = |token| Msg::ListedChunk {
        tab: id,
        token,
        entries: std::sync::Arc::new(vec![entry.clone()]),
    };
    h.send(head(token));
    h.settle();
    assert_eq!(h.app().tab().len(), 2, "a head is ignored when the listing is complete");
    h.send(Msg::Preview(crate::screens::Preview::Loading));
    h.settle();
    assert_eq!(h.app().tab().len(), 0);
    h.send(head(token));
    h.settle();
    assert_eq!(h.app().tab().len(), 0, "a head with an outdated token is ignored");
    h.send(head(h.app().tab().listing_token));
    h.settle();
    assert_eq!(h.app().tab().len(), 1);
    assert!(h.app().tab().loading, "the listing is still being read");
    assert!(h.app().status().contains("1 items so far"), "{}", h.app().status());
    h.send(head(h.app().tab().listing_token));
    h.settle();
    assert_eq!(h.app().tab().len(), 2, "a further chunk is appended");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/screenshot_tabs.png"]
fn screenshot_tabs() {
    let (dir, dest) = dir_with_dest("shot-tabs");
    let mut h = harness(&dir);
    fs::write(dest.join("inner.md"), b"# hi").unwrap();
    h.send(Msg::NewTab);
    h.settle();
    go(&mut h, &dest);
    select_by_name(&mut h, "inner.md");
    h.save_png(std::path::Path::new("../tmp/screenshot_tabs.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn properties_show_rows_and_count_a_folder_in_the_background() {
    let dir = fixture("props");
    fs::write(dir.join("sub").join("deep.bin"), vec![0u8; 3000]).unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "sub");
    h.press_key(Key::Char('i'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "count", |app| {
        app.properties
            .as_ref()
            .is_some_and(|p| p.counts.is_some() && !p.counting)
    });
    let props = h.app().properties.as_ref().unwrap();
    assert_eq!(props.title, "sub");
    assert_eq!(props.counts.unwrap().bytes, 3000);
    assert_eq!(props.counts.unwrap().files, 1);
    assert!(props.rows.iter().any(|(n, _)| n == "Permissions"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(h.app().properties.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn listing_reports_symlinks_and_sniffs_extensionless_files() {
    let dir = fixture("symlink");
    std::os::unix::fs::symlink(dir.join("sub"), dir.join("link-to-sub")).unwrap();
    std::os::unix::fs::symlink(dir.join("missing"), dir.join("dangling")).unwrap();
    let mut zip = b"PK\x03\x04".to_vec();
    zip.extend_from_slice(&[0u8; 32]);
    fs::write(dir.join("noext"), zip).unwrap();
    let entries = mykrut_core::LocalFs::list_sync(&dir).unwrap();
    let find = |n: &str| entries.iter().find(|e| e.name() == n).unwrap();
    assert!(find("link-to-sub").is_dir() && find("link-to-sub").is_symlink);
    assert!(find("dangling").is_symlink);
    assert_eq!(find("noext").mime.as_deref(), Some("application/zip"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn search_finds_nested_files_and_close_restores_the_listing() {
    let dir = fixture("search");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/Needle.txt"), b"x").unwrap();
    fs::write(dir.join("sub/other.txt"), b"x").unwrap();
    fs::write(dir.join(".hidden-needle"), b"x").unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    h.settle();
    h.send(Msg::SearchEdited("needle".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 1
    });
    let hit = h.app().tab().entry(0).unwrap();
    assert_eq!(hit.name(), "sub/deeper/Needle.txt");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::SearchClose);
    h.settle();
    assert_eq!(h.app().tab().len(), 2);
    assert!(h.app().tab().search.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_query_discards_results_of_the_old_one() {
    let dir = fixture("search2");
    fs::write(dir.join("alpha.txt"), b"x").unwrap();
    fs::write(dir.join("beta.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("alpha".to_owned()));
    h.send(Msg::SearchEdited("beta".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() >= 1
    });
    let names: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(names, ["beta.txt"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn open_item_location_leaves_the_results_and_selects_the_hit_in_its_folder() {
    let dir = fixture("locate");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/Needle.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("needle".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 1
    });
    pick(&mut h, 0, crate::menu::Action::OpenLocation);
    wait_for(&mut h, "folder of the hit", |app| {
        app.tab().search.is_none() && app.tab().selected.len() == 1 && !app.tab().loading
    });
    let tab = h.app().tab();
    assert_eq!(tab.current, dir.join("sub/deeper"));
    assert_eq!(tab.entry(tab.cursor.unwrap()).unwrap().name(), "Needle.txt");
    fs::remove_dir_all(&dir).unwrap();
}

fn pick(h: &mut Harness<FileManager>, row: usize, action: crate::menu::Action) {
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    let index = h
        .app()
        .menu
        .as_ref()
        .unwrap()
        .actions
        .iter()
        .position(|a| *a == action)
        .unwrap();
    h.send(Msg::MenuPick(index));
    h.settle();
}

#[test]
fn context_menu_adds_a_bookmark_and_opens_a_folder_in_a_tab() {
    let dir = fixture("bookmark");
    let mut h = harness(&dir);
    let row = h.app().tab().entries().position(|e| e.name() == "sub").unwrap();
    pick(&mut h, row, crate::menu::Action::AddBookmark);
    assert!(
        h.app()
            .bookmarks
            .entries
            .iter()
            .any(|b| b.path == dir.join("sub").display().to_string())
    );
    h.rect("place-1000").unwrap();
    pick(&mut h, row, crate::menu::Action::NewTab);
    wait_for(&mut h, "tab", |app| app.tabs.len() == 2 && !app.tab().loading);
    assert_eq!(h.app().tab().current, dir.join("sub"));
    h.send(Msg::RemoveBookmark(dir.join("sub")));
    h.settle();
    assert!(
        h.app()
            .bookmarks
            .entries
            .iter()
            .all(|b| b.path != dir.join("sub").display().to_string())
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn settings_dialog_changes_theme_and_thumbnail_size() {
    let dir = fixture("settings");
    let mut h = harness(&dir);
    h.press_key(Key::Char(','), Modifiers::CTRL).unwrap();
    h.settle();
    assert!(h.app().settings_open);
    h.click("set-thumbs-1").unwrap();
    h.settle();
    assert_eq!(h.app().thumbs.size, mykrut_core::ThumbSize::Large);
    h.click("set-theme-1").unwrap();
    h.settle();
    assert!(!h.app().dark_theme);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/screenshot_settings.png"))
        .unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(!h.app().settings_open);
    h.send(Msg::SetDarkTheme(true));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_dropped_from_another_application_are_copied_here() {
    let (dir, dest) = dir_with_dest("drop");
    let outside = fixture("drop-outside");
    fs::write(outside.join("dropped.txt"), b"from outside").unwrap();
    let mut h = harness(&dest);
    h.drop_files("t0-files-pane", vec![outside.join("dropped.txt")])
        .unwrap();
    wait_for(&mut h, "copy", |app| {
        app.transfer.is_none() && !app.tab().loading && app.tab().len() == 1
    });
    assert_eq!(fs::read(dest.join("dropped.txt")).unwrap(), b"from outside");
    assert!(outside.join("dropped.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

#[test]
fn bulk_rename_applies_the_pattern_and_can_be_undone() {
    let dir = fixture("bulk");
    for n in ["b.txt", "c.txt"] {
        fs::write(dir.join(n), n).unwrap();
    }
    let mut h = harness(&dir);
    select_by_name(&mut h, "b.txt");
    let c = h.app().tab().entries().position(|e| e.name() == "c.txt").unwrap();
    h.send(Msg::RowDown {
        row: c,
        modifiers: Modifiers::CTRL,
        clicks: 1,
    });
    h.settle();
    h.press_key(Key::F(6), Modifiers::NONE).unwrap();
    h.settle();
    h.send(Msg::DialogInput(crate::bulk::DEFAULT_PATTERN.to_owned()));
    h.settle();
    h.rect("bulk-row-0").unwrap();
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "rename", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "b_001.txt")
    });
    assert!(dir.join("c_002.txt").exists() && !dir.join("b.txt").exists());
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "undo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "b.txt")
    });
    assert!(dir.join("c.txt").exists() && !dir.join("b_001.txt").exists());
    h.press_key(Key::Char('y'), Modifiers::CTRL).unwrap();
    wait_for(&mut h, "redo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "c_002.txt")
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bulk_rename_rejects_duplicate_targets() {
    let dir = fixture("bulkdup");
    fs::write(dir.join("b.txt"), b"b").unwrap();
    let paths = vec![dir.join("a.txt"), dir.join("b.txt")];
    crate::bulk::plan(&paths, "same").unwrap_err();
    crate::bulk::plan(&paths, "x{idx}").unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn undo_reverts_rename_move_and_create() {
    let (dir, dest) = dir_with_dest("undo");
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::StartRename);
    h.send(Msg::DialogInput("renamed.txt".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "rename", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "renamed.txt")
    });
    h.send(Msg::Undo);
    wait_for(&mut h, "undo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "a.txt")
    });
    h.send(Msg::Redo);
    wait_for(&mut h, "redo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "renamed.txt")
    });

    select_by_name(&mut h, "renamed.txt");
    h.send(Msg::Cut);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "move", |app| {
        app.transfer.is_none() && !app.tab().loading && app.tab().len() == 1
    });
    assert!(dest.join("renamed.txt").exists());
    h.send(Msg::Undo);
    wait_for(&mut h, "undo move", |app| !app.tab().loading && app.tab().len() == 0);
    assert!(dir.join("renamed.txt").exists());
    assert!(h.app().error.is_none(), "{:?}", h.app().error);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn compress_and_extract_round_trip() {
    let dir = fixture("archive");
    fs::write(dir.join("one.txt"), b"one").unwrap();
    for name in ["pack.zip", "pack.tar.gz"] {
        let archive = crate::archive::compress(&dir, name, &[dir.join("one.txt")], None).unwrap();
        assert!(crate::archive::is_archive_path(&archive));
        let out = crate::archive::extract(&archive, None).ok().unwrap();
        assert_eq!(fs::read(out.join("one.txt")).unwrap(), b"one");
    }
    let folders = |app: &FileManager| app.tab().entries().filter(|e| e.is_dir()).count();
    let mut h = harness(&dir);
    let before = folders(h.app());
    select_by_name(&mut h, "pack.zip");
    h.send(Msg::Extract);
    wait_for(&mut h, "extract", |app| {
        !app.tab().loading && folders(app) == before + 1
    });
    h.send(Msg::Undo);
    wait_for(&mut h, "undo", |app| !app.tab().loading && folders(app) == before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn encrypted_archive_asks_for_password() {
    use crate::archive::ExtractError;
    let dir = fixture("encrypted");
    fs::write(dir.join("a.txt"), b"hi").unwrap();
    let made = std::process::Command::new("7z")
        .current_dir(&dir)
        .args(["a", "-psecret", "-mhe=on", "e.7z", "a.txt"])
        .output();
    if !made.is_ok_and(|o| o.status.success()) {
        fs::remove_dir_all(&dir).unwrap();
        return;
    }
    let archive = dir.join("e.7z");
    assert!(matches!(
        crate::archive::extract(&archive, None),
        Err(ExtractError::NeedsPassword)
    ));
    assert!(matches!(
        crate::archive::extract(&archive, Some("nope")),
        Err(ExtractError::NeedsPassword)
    ));
    let out = crate::archive::extract(&archive, Some("secret")).ok().unwrap();
    assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"hi");

    let mut h = harness(&dir);
    select_by_name(&mut h, "e.7z");
    h.send(Msg::Extract);
    wait_for(&mut h, "password dialog", |app| {
        matches!(
            app.dialog,
            Some(crate::model::Dialog::ExtractPassword { retry: false, .. })
        )
    });
    h.send(Msg::DialogInput("secret".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "extracted", |app| {
        app.dialog.is_none() && app.error.is_none() && app.tab().entries().filter(|e| e.is_dir()).count() == 3
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn symlink_rows_get_an_emblem_over_the_icon() {
    let dir = fixture("emblem");
    std::os::unix::fs::symlink(dir.join("sub"), dir.join("link-to-sub")).unwrap();
    let mut h = harness(&dir);
    h.settle();
    let index = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.is_symlink))
        .unwrap();
    let icon = h.rect(format!("t0-row-{index}-icon").as_str()).unwrap();
    let emblem = h.rect(format!("t0-row-{index}-icon-link").as_str()).unwrap();
    assert!(emblem.width > 0.0 && emblem.width < icon.width);
    assert!(emblem.x >= icon.x && emblem.y + emblem.height <= icon.y + icon.height + 0.5);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn scrolling_over_the_tab_strip_cycles_the_tabs() {
    let (dir, _dest) = dir_with_dest("tab_scroll");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().active, 1);
    h.scroll("tab-strip", 0.0, -40.0).unwrap();
    h.settle();
    assert_eq!(h.app().active, 0);
    h.scroll("tab-strip", 0.0, 40.0).unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_context_menu_opens_where_the_pointer_is_in_the_window() {
    let (dir, _dest) = dir_with_dest("menu_at");
    let mut h = harness(&dir);
    h.settle();
    let row = h.rect("t0-row-0").unwrap();
    let (x, y) = (row.x + 30.0, row.y + 5.0);
    h.context_click(zelazo::test::Selector::Point(x, y)).unwrap();
    h.settle();
    let at = h.app().menu.as_ref().expect("a menu").at;
    assert!(
        (at.0 - x).abs() < 0.5 && (at.1 - y).abs() < 0.5,
        "{at:?} vs {:?}",
        (x, y)
    );
    h.rect("context-menu").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_sort_order_is_remembered_per_folder() {
    let dir = fixture("sort_folder");
    fs::create_dir_all(dir.join("other")).unwrap();
    let mut h = harness(&dir);
    h.settle();
    h.send(Msg::SortBy(crate::listing::SortKey::Size));
    h.send(Msg::SortBy(crate::listing::SortKey::Size));
    h.settle();
    let chosen = h.app().tab().sort;
    assert_eq!(chosen.key, crate::listing::SortKey::Size);
    assert!(chosen.descending);
    h.send(Msg::Go(dir.join("other")));
    wait_for(&mut h, "other folder", |app| {
        app.tab().current.ends_with("other") && !app.tab().loading
    });
    assert_eq!(h.app().tab().sort, crate::listing::Sort::default());
    h.send(Msg::Go(dir.clone()));
    wait_for(&mut h, "first folder", |app| {
        app.tab().current == dir && !app.tab().loading
    });
    assert_eq!(h.app().tab().sort, chosen);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
