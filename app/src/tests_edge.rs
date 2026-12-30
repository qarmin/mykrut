use std::fs;

use zelazo::app::Key;

use crate::{
    icons::IconStyle,
    model::Msg,
    tests::{fixture, harness, wait_for},
    tests_features::wait_idle,
};

#[test]
fn navigating_to_a_missing_or_unreadable_folder_keeps_the_app_usable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("edge");
    let mut h = harness(&dir);
    h.send(Msg::PathSubmit(dir.join("nope").display().to_string()));
    wait_idle(&mut h);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let locked = dir.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    h.send(Msg::Go(locked.clone()));
    wait_idle(&mut h);
    let readable = fs::read_dir(&locked).is_ok();
    if !readable {
        assert!(h.app().tab().error.is_some(), "no error shown for an unreadable folder");
    }
    h.send(Msg::Up);
    wait_idle(&mut h);
    assert_eq!(h.app().tab().current, dir);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_deleted_before_it_opens_shows_an_error_and_up_recovers() {
    let dir = fixture("edge-gone");
    let inner = dir.join("sub");
    let mut h = harness(&dir);
    fs::remove_dir_all(&inner).unwrap();
    h.send(Msg::Go(inner));
    wait_idle(&mut h);
    assert!(h.app().tab().error.is_some());
    assert_eq!(h.app().tab().len(), 0);
    h.send(Msg::Up);
    wait_idle(&mut h);
    assert_eq!(h.app().tab().current, dir);
    assert!(h.app().tab().error.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn names_with_odd_characters_list_and_draw() {
    let dir = fixture("odd-names");
    for name in [
        "tab\there.txt",
        "new\nline.txt",
        "za\u{17c}\u{f3}\u{142}\u{107}-\u{105}\u{119}.txt",
        "  spaces  ",
        "%20.txt",
        "very-long-".repeat(20).as_str(),
    ] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    h.system_fonts_when_missing();
    wait_idle(&mut h);
    assert_eq!(h.app().tab().len(), 8);
    h.frame().unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn very_long_folder_names_do_not_overflow_tabs_breadcrumbs_or_titles() {
    let dir = fixture("long-folder");
    let long = dir.join("long-folder-name-".repeat(14));
    fs::create_dir_all(&long).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::Go(long));
    wait_idle(&mut h);
    h.send(Msg::AddBookmark);
    h.send(Msg::NewTab);
    h.send(Msg::ToggleSplit);
    wait_idle(&mut h);
    let diagnostics = h.diagnostics().unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn big_grid_items_shrink_to_fit_a_narrow_split_pane() {
    let dir = fixture("grid-narrow");
    let mut h = harness(&dir);
    h.send(Msg::SetItemSize(256));
    h.send(Msg::ToggleView);
    h.send(Msg::ToggleSplit);
    h.send(Msg::SplitResize(0.1));
    wait_idle(&mut h);
    let diagnostics = h.diagnostics().unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn trash_undo_redo_and_restore_from_the_trash_view_use_the_real_trash_layout() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("trash");
    // a name no other test has in the can they share
    fs::rename(dir.join("a.txt"), dir.join("round-trip.txt")).unwrap();
    let mut h = harness(&dir);
    let file = dir.join("round-trip.txt");
    h.click("t0-row-1").unwrap();
    h.send(Msg::TrashSelected);
    wait_for(&mut h, "trash", |app| {
        !app.tab().loading && app.tab().entries().all(|e| e.name() != "round-trip.txt")
    });
    assert!(!file.exists());
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    assert!(trash.join("round-trip.txt").exists(), "{trash:?}");

    h.send(Msg::Undo);
    wait_for(&mut h, "undo", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == "round-trip.txt")
    });
    assert_eq!(fs::read(&file).unwrap(), b"hello");
    h.send(Msg::Redo);
    wait_for(&mut h, "redo", |app| {
        !app.tab().loading && app.tab().entries().all(|e| e.name() != "round-trip.txt")
    });

    h.send(Msg::Go(trash.clone()));
    wait_for(&mut h, "trash view", |app| {
        app.tab().in_trash() && app.tab().entries().any(|e| e.name() == "round-trip.txt")
    });
    h.rect("t0-trash-restore").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert!(!h.app().tab().can_go_up(), "Up stays in the trash can");
    h.send(Msg::Up);
    assert_eq!(h.app().tab().current, trash);
    let origin_header = format!("t0-sort-{}", crate::listing::SortKey::Origin.index());
    assert_eq!(
        h.text(format!("{origin_header}-label").as_str()).as_deref(),
        Some("Original location")
    );
    h.click(origin_header.as_str()).unwrap();
    assert_eq!(h.app().tab().sort.key, crate::listing::SortKey::Origin);
    h.rect(format!("{origin_header}-arrow").as_str()).unwrap();
    let row = h
        .app()
        .tab()
        .entries()
        .position(|e| e.name() == "round-trip.txt")
        .unwrap();
    let origin = h.text(format!("t0-row-{row}-origin").as_str()).unwrap_or_default();
    assert!(origin.starts_with('~') || origin.starts_with('/'), "{origin:?}");
    let shown = h
        .app()
        .tab()
        .entries()
        .find(|e| e.name() == "round-trip.txt")
        .unwrap()
        .mtime;
    let deleted = mykrut_core::trash_io::deletion_time(&trash.join("round-trip.txt")).unwrap();
    assert_eq!(shown, deleted, "the trash lists the time of deletion");
    let row = h
        .app()
        .tab()
        .entries()
        .position(|e| e.name() == "round-trip.txt")
        .unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::RestoreSelected);
    let restored = file.clone();
    for _ in 0..200 {
        if restored.exists() {
            break;
        }
        h.settle();
        h.advance(30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(fs::read(&file).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_icon_style_redraws_without_diagnostics() {
    let dir = fixture("icon-style");
    let mut h = harness(&dir);
    for style in IconStyle::ALL.into_iter().rev() {
        h.send(Msg::SetIconStyle(style));
        wait_idle(&mut h);
        assert!(h.diagnostics().unwrap().is_empty(), "{style:?}: {:?}", h.diagnostics());
        assert_eq!(h.app().icon_style, style);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unreachable_remote_location_asks_for_a_password_or_reports_a_missing_gio() {
    let dir = fixture("remote");
    let mut h = harness(&dir);
    h.send(Msg::PathSubmit("sftp://127.0.0.1:1/".to_owned()));
    wait_for(&mut h, "remote answer", |app| {
        app.dialog.is_some() || app.error.is_some()
    });
    if let Some(crate::model::Dialog::ServerLogin(login)) = &h.app().dialog {
        assert!(!login.ask.refused);
        h.send(Msg::DialogInput("secret".to_owned()));
        h.rect("dialog-name").unwrap();
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::DialogCancel);
    }
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_column_edge_resizes_it_and_rows_follow() {
    let dir = fixture("colresize");
    let mut h = harness(&dir);
    let before = h.rect("t0-row-0-size").unwrap();
    h.drag("t0-grab-0", "t0-sort-0").unwrap();
    h.settle();
    let after = h.rect("t0-row-0-size").unwrap();
    assert!((after.width - before.width).abs() > 1.0, "{before:?} -> {after:?}");
    assert!((h.app().col_widths[0] - 90.0).abs() > 1.0);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/columns.png")).unwrap();
    h.send(Msg::ResizeColumn(crate::columns::Column::Size, 90.0));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn properties_dialog_edits_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("chmod");
    fs::set_permissions(dir.join("a.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowProperties);
    h.send(Msg::Props(crate::props_tabs::PropsMsg::Page(
        crate::props_tabs::PropsPage::Permissions,
    )));
    wait_idle(&mut h);
    h.rect("perm-2-2").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/chmod.png")).unwrap();
    h.click("perm-2-2").unwrap();
    h.click("perm-0-1").unwrap();
    h.click("props-chmod").unwrap();
    wait_for(&mut h, "chmod", |_| {
        fs::metadata(dir.join("a.txt")).is_ok_and(|m| m.permissions().mode() & 0o777 == 0o746)
    });
    assert!(h.app().properties.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn emptying_the_trash_asks_first() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("empty-trash");
    // a name no other test has in the can they share
    fs::rename(dir.join("a.txt"), dir.join("emptied.txt")).unwrap();
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::TrashSelected);
    wait_for(&mut h, "trash", |app| {
        !app.tab().loading && app.tab().entries().all(|e| e.name() != "emptied.txt")
    });
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    assert!(trash.join("emptied.txt").exists());
    assert!(h.app().trash_full, "the sidebar shows the full trash");
    h.send(Msg::EmptyTrash);
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::ConfirmEmptyTrash));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-cancel").unwrap();
    assert!(trash.join("emptied.txt").exists());
    h.send(Msg::EmptyTrash);
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "emptied", |_| !trash.join("emptied.txt").exists());
    // other tests may trash something between the refresh and the check, so only agreement at some time is asked for
    let agrees = (0..100).any(|_| {
        h.send(Msg::Refresh);
        h.settle();
        h.app().trash_full == crate::places::trash_has_items()
    });
    assert!(agrees);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_many_files_asks_for_confirmation() {
    let dir = fixture("bulk-open");
    for i in 0..6 {
        fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
    }
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.press_key(Key::Enter, zelazo::app::Modifiers::NONE).unwrap();
    h.settle();
    let asked = matches!(&h.app().dialog, Some(crate::model::Dialog::ConfirmOpen { files, folders }) if files.len() == 7 && folders.len() == 1);
    assert!(asked);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-cancel").unwrap();
    assert!(h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_dialog_renders_cleanly_and_escape_closes_it() {
    let dir = fixture("dialog-sweep");
    let mut h = harness(&dir);
    let openers: Vec<Msg> = vec![
        Msg::StartNewFolder,
        Msg::StartNewFile,
        Msg::StartRename,
        Msg::StartCompress,
        Msg::StartBulkRename,
        Msg::EmptyTrash,
        Msg::ExtractNeedsPassword {
            archives: vec![dir.join("a.7z")],
            retry: false,
            into: None,
        },
        Msg::ExtractNeedsPassword {
            archives: vec![dir.join("a.7z")],
            retry: true,
            into: None,
        },
    ];
    for (i, opener) in openers.into_iter().enumerate() {
        if matches!(opener, Msg::StartRename) {
            h.send(Msg::RowDown {
                row: 0,
                modifiers: zelazo::app::Modifiers::NONE,
                clicks: 1,
                origin: (0.0, 0.0),
                on_item: false,
            });
        } else {
            h.send(Msg::SelectAll);
        }
        h.settle();
        h.send(opener);
        h.settle();
        assert!(h.app().dialog.is_some(), "opener {i} opened no dialog");
        let card = if matches!(h.app().dialog, Some(crate::model::Dialog::Rename(_))) {
            "rename-popover"
        } else {
            "dialog"
        };
        assert!(h.rect(card).is_ok(), "opener {i}: {card} not in the tree");
        assert!(h.diagnostics().unwrap().is_empty(), "opener {i}: {:?}", h.diagnostics());
        h.press_key(Key::Escape, zelazo::app::Modifiers::NONE).unwrap();
        h.settle();
        assert!(h.app().dialog.is_none(), "opener {i}: Escape did not close the dialog");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn context_menus_render_cleanly_and_their_dialog_actions_open() {
    use crate::menu::{Action, actions_for};
    let dir = fixture("menu-sweep");
    let mut h = harness(&dir);
    for on_row in [false, true] {
        h.send(Msg::OpenMenu(120.0, 120.0, on_row.then_some(0)));
        h.settle();
        assert!(h.app().menu.is_some(), "on_row={on_row}: menu not opened");
        assert!(h.rect("context-menu").is_ok(), "on_row={on_row}: menu not in the tree");
        assert!(
            h.diagnostics().unwrap().is_empty(),
            "on_row={on_row}: {:?}",
            h.diagnostics()
        );
        h.press_key(Key::Escape, zelazo::app::Modifiers::NONE).unwrap();
        h.settle();
        assert!(h.app().menu.is_none(), "on_row={on_row}: Escape did not close the menu");
    }
    for action in [
        Action::OpenWith,
        Action::Properties,
        Action::Rename,
        Action::Compress,
        Action::NewFolderWith,
    ] {
        assert!(actions_for(true, false).contains(&action));
        h.send(Msg::RowDown {
            row: 0,
            modifiers: zelazo::app::Modifiers::NONE,
            clicks: 1,
            origin: (0.0, 0.0),
            on_item: false,
        });
        h.settle();
        h.send(Msg::OpenMenu(120.0, 120.0, Some(0)));
        let shown = &h.app().menu.as_ref().unwrap().actions;
        let index = shown.iter().position(|a| *a == action).unwrap();
        h.send(Msg::MenuPick(index));
        h.settle();
        assert!(h.app().menu.is_none(), "{action:?}: menu still open");
        assert!(h.diagnostics().unwrap().is_empty(), "{action:?}: {:?}", h.diagnostics());
        h.press_key(Key::Escape, zelazo::app::Modifiers::NONE).unwrap();
        h.settle();
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn search_in_the_trash_finds_deleted_files_with_their_deletion_time() {
    let _guard = crate::tests::trash_lock();
    let dir = fixture("trash-search");
    // a name no other test has in the can they share
    fs::rename(dir.join("a.txt"), dir.join("searched-for.txt")).unwrap();
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::TrashSelected);
    wait_for(&mut h, "trash", |app| {
        !app.tab().loading && app.tab().entries().all(|e| e.name() != "searched-for.txt")
    });
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    h.send(Msg::Go(trash.clone()));
    wait_for(&mut h, "trash view", |app| app.tab().in_trash() && !app.tab().loading);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("searched-for.txt".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() >= 1
    });
    let hit = h
        .app()
        .tab()
        .entries()
        .find(|e| e.name() == "searched-for.txt")
        .unwrap()
        .mtime;
    assert_eq!(
        Some(hit),
        mykrut_core::trash_io::deletion_time(&trash.join("searched-for.txt"))
    );
    fs::remove_file(trash.join("searched-for.txt")).unwrap();
    let _ = fs::remove_file(trash.parent().unwrap().join("info/searched-for.txt.trashinfo"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_name_dialog_hints_at_a_hidden_or_unusable_name() {
    let dir = fixture("name_hint");
    let mut h = harness(&dir);
    h.send(Msg::StartNewFolder);
    h.settle();
    h.rect("dialog-name-hint").unwrap_err();
    h.send(Msg::DialogInput(".git".to_owned()));
    h.settle();
    h.rect("dialog-name-hint").unwrap();
    h.send(Msg::DialogInput("a/b".to_owned()));
    h.settle();
    h.rect("dialog-name-hint").unwrap();
    h.send(Msg::DialogOk);
    h.settle();
    assert_eq!(
        h.app().dialog,
        Some(crate::model::Dialog::NewFolder),
        "an unusable name keeps the dialog"
    );
    assert_eq!(h.app().dialog_text, "a/b");
    h.send(Msg::DialogInput("fine".to_owned()));
    h.settle();
    h.rect("dialog-name-hint").unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
