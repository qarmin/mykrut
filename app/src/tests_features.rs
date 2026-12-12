use std::fs;

use zelazo_app::Key;

use crate::model::Msg;
use crate::tests::{fixture, harness};

#[test]
fn split_view_shows_two_panes_and_clicking_the_other_activates_it() {
    let dir = fixture("split");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    assert_eq!(h.app().split, Some([0, 1]));
    assert_eq!(h.app().active, 0);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.rect("t1-row-1").unwrap();
    h.click("t1-row-1").unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn f5_copies_the_selection_into_the_other_pane_folder() {
    let dir = fixture("split-copy");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.send(Msg::Activate(1, Box::new(Msg::Go(dir.join("sub")))));
    h.settle();
    h.send(Msg::SelectTab(0));
    h.settle();
    h.click("t0-row-1").unwrap();
    h.press_key(Key::F(5), zelazo_app::Modifiers { shift: true, ..Default::default() }).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !dir.join("sub/a.txt").exists() && std::time::Instant::now() < deadline {
        h.settle();
        h.advance(30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(dir.join("sub/a.txt").exists());
    assert!(dir.join("a.txt").exists());
    assert_eq!(h.app().split, Some([0, 1]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_a_tab_leaves_split_view() {
    let dir = fixture("split-close");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.send(Msg::CloseTab(1));
    h.settle();
    assert_eq!(h.app().split, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/split.png for a visual check"]
fn split_screenshot() {
    let dir = fixture("split-shot");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    h.save_png(std::path::Path::new("../tmp/split.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn open_with_runs_a_typed_command_on_the_selection() {
    let dir = fixture("openwith");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_some());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let copy = dir.join("copied.txt");
    h.send(Msg::OpenWithCommand(format!("cp %f {}", copy.display())));
    h.send(Msg::OpenWithRun);
    h.settle();
    assert!(h.app().open_with.is_none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !copy.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(fs::read(&copy).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn open_with_is_skipped_for_folders_and_closes_with_escape() {
    let dir = fixture("openwith-dir");
    let mut h = harness(&dir);
    h.click("t0-row-0").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_none());
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_some());
    h.press_key(Key::Escape, zelazo_app::Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().open_with.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/open_with.png for a visual check"]
fn open_with_screenshot() {
    let dir = fixture("openwith-shot");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    h.save_png(std::path::Path::new("../tmp/open_with.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

fn sample_devices(dir: &std::path::Path) -> Vec<crate::devices::Device> {
    use crate::devices::Device;
    vec![
        Device { device: "/dev/sdb1".into(), name: "Stick".into(), mount: Some(dir.to_path_buf()), size: 8_000_000, used_fraction: Some(40) },
        Device { device: "/dev/sdc1".into(), name: "Spare".into(), mount: None, size: 500, used_fraction: None },
    ]
}

#[test]
fn mounted_device_in_the_sidebar_navigates_and_is_drawn_without_diagnostics() {
    let dir = fixture("devices");
    let other = fixture("devices-other");
    let mut h = harness(&other);
    h.send(Msg::DevicesListed(sample_devices(&dir)));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("place-2000").unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.rect("eject-0").unwrap();
    h.rect("device-0-usage").unwrap();
    h.save_png(std::path::Path::new("../tmp/devices.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn new_file_creates_an_empty_file_and_refuses_to_overwrite() {
    let dir = fixture("newfile");
    let mut h = harness(&dir);
    h.press_key(Key::Char('n'), zelazo_app::Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::NewFile));
    h.send(Msg::DialogInput("fresh.txt".to_owned()));
    h.send(Msg::DialogOk);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !dir.join("fresh.txt").exists() && std::time::Instant::now() < deadline {
        h.settle();
        h.advance(30);
    }
    assert_eq!(fs::read(dir.join("fresh.txt")).unwrap(), b"");
    h.send(Msg::StartNewFile);
    h.send(Msg::DialogInput("a.txt".to_owned()));
    h.send(Msg::DialogOk);
    h.settle();
    h.advance(100);
    h.settle();
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"hello");
    assert!(h.app().error.is_some());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hidden_columns_disappear_from_header_and_rows() {
    let dir = fixture("columns");
    let mut h = harness(&dir);
    h.rect("t0-sort-1").unwrap();
    h.rect("t0-row-0-kind").unwrap();
    h.send(Msg::SetColumn(0, false));
    h.send(Msg::SetColumn(2, false));
    h.settle();
    h.rect("t0-sort-1").unwrap_err();
    h.rect("t0-row-0-size").unwrap_err();
    h.rect("t0-row-0-kind").unwrap_err();
    h.rect("t0-row-0-modified").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn auto_refresh_picks_up_new_files_only_when_enabled() {
    let dir = fixture("watch");
    let mut h = harness(&dir);
    h.send(Msg::SetAutoRefresh(true));
    h.send(Msg::Refresh);
    h.settle();
    fs::write(dir.join("new.txt"), b"x").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !h.app().tab().entries().any(|e| e.name() == "new.txt") && std::time::Instant::now() < deadline {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(h.app().tab().entries().any(|e| e.name() == "new.txt"));
    h.send(Msg::SetAutoRefresh(false));
    for _ in 0..20 {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    fs::write(dir.join("later.txt"), b"x").unwrap();
    for _ in 0..20 {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!h.app().tab().entries().any(|e| e.name() == "later.txt"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_the_divider_resizes_the_panes() {
    let dir = fixture("divider");
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let before = h.rect("pane-0").unwrap();
    h.drag("split-panes-divider", "t1-files-pane").unwrap();
    h.settle();
    let after = h.rect("pane-0").unwrap();
    assert!(after.width > before.width, "{before:?} -> {after:?}");
    assert!(h.app().split_ratio > 0.5);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/split.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

fn wait_idle(h: &mut zelazo_test::Harness<crate::model::FileManager>) {
    for _ in 0..10 {
        h.settle();
        h.advance(30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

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
fn a_deleted_current_folder_shows_an_error_and_up_recovers() {
    let dir = fixture("edge-gone");
    let inner = dir.join("sub");
    let mut h = harness(&dir);
    h.send(Msg::Go(inner.clone()));
    wait_idle(&mut h);
    fs::remove_dir_all(&inner).unwrap();
    h.send(Msg::Refresh);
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
    for name in ["tab\there.txt", "new\nline.txt", "za\u{17c}\u{f3}\u{142}\u{107}-\u{105}\u{119}.txt", "  spaces  ", "%20.txt", "very-long-".repeat(20).as_str()] {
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

/// The tests share one isolated trash, so the ones that empty or inspect it run one at a time.
static TRASH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn wait_for(h: &mut zelazo_test::Harness<crate::model::FileManager>, what: &str, cond: impl Fn(&crate::model::FileManager) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        h.settle();
        if cond(h.app()) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "timed out waiting for {what}");
        h.advance(30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn trash_undo_redo_and_restore_from_the_trash_view_use_the_real_trash_layout() {
    let _guard = TRASH_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = fixture("trash");
    let mut h = harness(&dir);
    let file = dir.join("a.txt");
    h.click("t0-row-1").unwrap();
    h.send(Msg::TrashSelected);
    wait_for(&mut h, "trash", |app| !app.tab().loading && app.tab().entries().all(|e| e.name() != "a.txt"));
    assert!(!file.exists());
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    assert!(trash.join("a.txt").exists(), "{trash:?}");

    h.send(Msg::Undo);
    wait_for(&mut h, "undo", |app| !app.tab().loading && app.tab().entries().any(|e| e.name() == "a.txt"));
    assert_eq!(fs::read(&file).unwrap(), b"hello");
    h.send(Msg::Redo);
    wait_for(&mut h, "redo", |app| !app.tab().loading && app.tab().entries().all(|e| e.name() != "a.txt"));

    h.send(Msg::Go(trash));
    wait_for(&mut h, "trash view", |app| app.tab().in_trash() && app.tab().entries().any(|e| e.name() == "a.txt"));
    h.rect("trash-restore").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let row = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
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
fn monochrome_icon_setting_redraws_without_diagnostics() {
    let dir = fixture("mono");
    let mut h = harness(&dir);
    h.send(Msg::SetMonoIcons(true));
    wait_idle(&mut h);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert!(h.app().mono_icons);
    h.send(Msg::SetMonoIcons(false));
    wait_idle(&mut h);
    assert!(!h.app().mono_icons);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unreachable_remote_location_asks_for_a_password_or_reports_a_missing_gio() {
    let dir = fixture("remote");
    let mut h = harness(&dir);
    h.send(Msg::PathSubmit("sftp://127.0.0.1:1/".to_owned()));
    wait_for(&mut h, "remote answer", |app| app.dialog.is_some() || app.error.is_some());
    if let Some(crate::model::Dialog::RemotePassword { retry, .. }) = &h.app().dialog {
        assert!(!retry);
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
    h.send(Msg::ResizeColumn(0, 90.0));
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
    wait_idle(&mut h);
    h.rect("perm-2-2").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/chmod.png")).unwrap();
    h.click("perm-2-2").unwrap();
    h.click("perm-0-1").unwrap();
    h.click("props-chmod").unwrap();
    wait_for(&mut h, "chmod", |_| fs::metadata(dir.join("a.txt")).is_ok_and(|m| m.permissions().mode() & 0o777 == 0o746));
    assert!(h.app().properties.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn emptying_the_trash_asks_first() {
    let _guard = TRASH_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = fixture("empty-trash");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::TrashSelected);
    wait_for(&mut h, "trash", |app| !app.tab().loading && app.tab().entries().all(|e| e.name() != "a.txt"));
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    assert!(trash.join("a.txt").exists());
    h.send(Msg::EmptyTrash);
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::ConfirmEmptyTrash));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-cancel").unwrap();
    assert!(trash.join("a.txt").exists());
    h.send(Msg::EmptyTrash);
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "emptied", |_| !trash.join("a.txt").exists());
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
    h.press_key(Key::Enter, zelazo_app::Modifiers::NONE).unwrap();
    h.settle();
    assert!(matches!(h.app().dialog, Some(crate::model::Dialog::ConfirmOpen(ref p)) if p.len() == 7));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-cancel").unwrap();
    assert!(h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}
