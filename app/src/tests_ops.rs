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

pub(crate) fn select_by_name(h: &mut Harness<FileManager>, name: &str) {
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
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.settle();
}

pub(crate) fn dir_with_dest(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = fixture(name);
    let dest = dir.join("sub");
    (dir, dest)
}

pub(crate) fn go(h: &mut Harness<FileManager>, path: &Path) {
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
    wait_for(&mut h, "copy", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    assert!(dir.join("a.txt").exists());
    assert!(h.app().status().contains("Copied 1 item"), "{}", h.app().status());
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
    wait_for(&mut h, "move", |app| app.transfers.is_empty() && !app.tab().loading);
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
    wait_for(&mut h, "copy", |app| app.transfers.is_empty() && !app.tab().loading);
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
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    h.click("conflict-skip").unwrap();
    wait_for(&mut h, "done", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");

    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    h.click("conflict-replace").unwrap();
    wait_for(&mut h, "done", |app| app.transfers.is_empty() && !app.tab().loading);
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
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    h.click("conflict-cancel").unwrap();
    wait_for(&mut h, "done", |app| app.transfers.is_empty() && !app.tab().loading);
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
    h.settle();
    assert_eq!(
        h.text("t0-type-ahead-text").as_deref(),
        Some("m"),
        "the typed name shows in a chip"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Char('q'), Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.text("t0-type-ahead-text").as_deref(), Some("mq"));
    assert!(h.app().tab().type_ahead.as_ref().is_some_and(|t| !t.found));
    h.advance(u64::try_from(crate::tab::TYPEAHEAD_RESET.as_millis()).unwrap() + 50);
    h.settle();
    assert!(
        h.text("t0-type-ahead-text").is_none(),
        "the chip goes when typing pauses"
    );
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
    wait_for(&mut h, "the end of the delete", |app| app.deleting.is_empty());
    assert!(h.app().status().ends_with("1 item deleted"), "{}", h.app().status());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_running_permanent_delete_shows_its_count_and_cancels() {
    let dir = fixture("deleting");
    let mut h = harness(&dir);
    h.send(Msg::Preview(crate::screens_preview::Preview::Deleting(1234)));
    h.settle();
    assert!(
        h.app().status().ends_with("Deleting... 1,234 items removed"),
        "{}",
        h.app().status()
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(crate::deleting::CANCEL_DELETE_BUTTON).unwrap();
    h.send(Msg::DeleteDone(
        0,
        crate::deleting::DeleteEnd {
            deleted: 0,
            removed: 1300,
            cancelled: true,
            errors: vec![
                "/x/y: Permission denied".to_owned(),
                "/x/z: Permission denied".to_owned(),
            ],
        },
    ));
    h.settle();
    assert!(h.app().deleting.is_empty());
    assert_eq!(
        h.app().error.as_deref(),
        Some("/x/y: Permission denied (and 1 more error)")
    );
    let note = h.app().status_note.clone().unwrap_or_default();
    assert_eq!(note, "Deleting cancelled after 1,300 items");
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
fn going_up_keeps_the_crumb_of_the_folder_left_and_selects_that_folder() {
    let (dir, dest) = dir_with_dest("ct");
    fs::create_dir(dest.join("deeper")).unwrap();
    let mut h = harness(&dir);
    h.resize(1200, 600); // room for the whole trail
    go(&mut h, &dest.join("deeper"));
    let depth = dir.components().count();
    go(&mut h, &dir);
    assert_eq!(h.app().tab().current, dir);
    assert_eq!(
        h.app().tab().selected_paths(),
        std::slice::from_ref(&dest),
        "the folder on the way back is selected"
    );
    let ahead = format!("crumb-{}", depth + 1);
    assert_eq!(
        h.text(ahead.as_str()).as_deref(),
        Some("deeper"),
        "the trail stays in the path bar"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(ahead.as_str()).unwrap();
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, dest.join("deeper"));
    h.send(Msg::Up);
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    fs::create_dir(dir.join("other")).unwrap();
    go(&mut h, &dir.join("other"));
    assert!(h.text(ahead.as_str()).is_none(), "another branch drops the trail");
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
        result: Ok(std::sync::Arc::default()),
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
        result: Ok(std::sync::Arc::default()),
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
    assert!(h.app().status().contains("1 item so far"), "{}", h.app().status());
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
    assert!(props.owner_rows.iter().any(|(n, _)| n == "Permissions"));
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
    assert_eq!(find("noext").mime, Some("application/zip"));
    fs::remove_dir_all(&dir).unwrap();
}

pub(crate) fn pick(h: &mut Harness<FileManager>, row: usize, action: crate::menu::Action) {
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row)));
    h.settle();
    let path = h.app().menu.as_ref().unwrap().path_to(action).unwrap();
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Pick(path)));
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
    h.click("set-theme-2").unwrap();
    h.settle();
    assert!(!h.app().dark_theme);
    h.click("set-pages-tab-1").unwrap();
    h.settle();
    h.click("set-thumbs-1").unwrap();
    h.settle();
    assert_eq!(h.app().thumbs.size, mykrut_core::ThumbSize::Large);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/screenshot_settings.png"))
        .unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    assert!(!h.app().settings_open);
    h.send(Msg::SetThemeMode(crate::theme_mode::ThemeMode::Dark));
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
        app.transfers.is_empty() && !app.tab().loading && app.tab().len() == 1
    });
    assert_eq!(fs::read(dest.join("dropped.txt")).unwrap(), b"from outside");
    assert!(outside.join("dropped.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

#[test]
fn files_of_another_application_land_in_the_pane_or_the_folder_under_the_pointer() {
    let (dir, dest) = dir_with_dest("drop-place");
    fs::create_dir(dest.join("inner")).unwrap();
    let outside = fixture("drop-place-outside");
    for name in ["one.txt", "two.txt", "three.txt"] {
        fs::write(outside.join(name), b"x").unwrap();
    }
    for mode in [ViewMode::List, ViewMode::Grid] {
        let mut h = harness(&dest);
        h.send(Msg::SetViewMode(mode));
        h.send(Msg::ToggleSplit);
        h.settle();
        let [left, right] = h.app().split.unwrap();
        assert_eq!(h.app().active, left);
        h.send(Msg::Activate(left, Box::new(Msg::Go(dir.clone()))));
        h.settle();
        h.drop_files(format!("t{right}-files-pane").as_str(), vec![outside.join("one.txt")])
            .unwrap();
        wait_for(&mut h, "copy into the other pane", |app| app.transfers.is_empty());
        assert!(
            dest.join("one.txt").exists() && !dir.join("one.txt").exists(),
            "{mode:?}"
        );
        h.send(Msg::Finished(Ok(String::new())));
        h.settle();
        let row = h
            .app()
            .tab_at(right)
            .entries()
            .position(|e| e.name() == "inner")
            .unwrap();
        let item = if mode == ViewMode::List { "row" } else { "cell" };
        let key = format!("t{right}-{item}-{row}");
        h.hover_files(key.as_str(), vec![outside.join("two.txt")]).unwrap();
        assert_eq!(h.app().drop_target, Some((right, row)));
        h.drop_files(key.as_str(), vec![outside.join("two.txt")]).unwrap();
        wait_for(&mut h, "copy into the folder", |app| app.transfers.is_empty());
        assert!(dest.join("inner/two.txt").exists(), "{mode:?}");
        assert_eq!(h.app().drop_target, None);
        for left_over in [dest.join("one.txt"), dest.join("inner/two.txt")] {
            fs::remove_file(left_over).unwrap();
        }
    }
    let mut h = harness(&dest);
    h.send(Msg::SearchOpen);
    h.settle();
    h.drop_files("t0-files-pane", vec![outside.join("three.txt")]).unwrap();
    h.settle();
    assert!(h.app().transfers.is_empty() && h.app().status_note.is_some());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}
