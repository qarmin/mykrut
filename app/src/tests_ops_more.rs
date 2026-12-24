use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness, wait_for},
    tests_ops::{dir_with_dest, go, select_by_name},
};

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
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.settle();
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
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
    let form = crate::bulk::BulkForm::default();
    crate::bulk::plan(&paths, &form.rule("same")).unwrap_err();
    crate::bulk::plan(&paths, &form.rule("x{idx}")).unwrap();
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
        app.transfers.is_empty() && !app.tab().loading && app.tab().len() == 1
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
    fs::write(dir.join("two.txt"), b"two").unwrap();
    let both = [dir.join("one.txt"), dir.join("two.txt")];
    for name in ["pack.zip", "pack.tar.gz"] {
        let archive = crate::archive::tests::compress(&dir, name, &both, None);
        assert!(crate::archive::is_archive_path(&archive));
        let out = crate::archive::tests::extract(&archive, None).ok().unwrap();
        assert_eq!(fs::read(out.join("one.txt")).unwrap(), b"one");
        assert_eq!(fs::read(out.join("two.txt")).unwrap(), b"two");
        fs::remove_dir_all(out).unwrap();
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
fn an_archive_of_one_item_gives_that_item_without_a_folder_around_it() {
    let dir = fixture("archive-one");
    fs::create_dir(dir.join("proj")).unwrap();
    fs::write(dir.join("proj").join("main.rs"), b"fn main() {}").unwrap();
    for name in ["proj.zip", "proj.tar.gz"] {
        let archive = crate::archive::tests::compress(&dir, name, &[dir.join("proj")], None);
        let out = crate::archive::tests::extract(&archive, None).ok().unwrap();
        assert_eq!(out, dir.join("proj (1)"), "beside the original, which keeps its name");
        assert_eq!(fs::read(out.join("main.rs")).unwrap(), b"fn main() {}");
        fs::remove_dir_all(out).unwrap();
    }
    fs::remove_dir_all(dir.join("proj")).unwrap();
    let out = crate::archive::tests::extract(&dir.join("proj.zip"), None)
        .ok()
        .unwrap();
    assert_eq!(
        out,
        dir.join("proj"),
        "the folder the archive is named after steps aside for it"
    );
    let leftovers: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".extracting"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    let single = crate::archive::tests::compress(&dir, "note.tar.gz", &[dir.join("a.txt")], None);
    assert_eq!(
        crate::archive::tests::extract(&single, None).ok().unwrap(),
        dir.join("a (1).txt")
    );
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
        crate::archive::tests::extract(&archive, None),
        Err(ExtractError::NeedsPassword)
    ));
    assert!(matches!(
        crate::archive::tests::extract(&archive, Some("nope")),
        Err(ExtractError::NeedsPassword)
    ));
    let out = crate::archive::tests::extract(&archive, Some("secret")).ok().unwrap();
    assert_eq!(fs::read(out).unwrap(), b"hi", "its single file, beside the archive");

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
        app.dialog.is_none() && app.error.is_none() && app.tab().entries().any(|e| e.name() == "a (2).txt")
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
    h.send(Msg::NewTab);
    h.settle();
    assert_eq!(h.app().active, 2);
    let strip = h.rect("tab-strip").unwrap();
    assert!(h.wheel_zooms_at(strip.x + 10.0, strip.y + strip.height / 2.0));
    let notch_up = 0.1_f32.exp2();
    h.pinch("tab-strip", notch_up).unwrap();
    h.settle();
    assert_eq!(h.app().active, 1);
    h.pinch("tab-strip", 1.0 / notch_up).unwrap();
    h.settle();
    assert_eq!(h.app().active, 2);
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

#[test]
fn rename_selects_the_name_without_the_extension_so_typing_keeps_it() {
    let dir = fixture("rename-stem");
    let mut h = harness(&dir);
    let row = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.press_key(Key::Char('b'), Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().dialog_text, "b.txt");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_finished_step_offers_undo_in_the_status_bar_until_it_expires() {
    let dir = fixture("undo-offer");
    let mut h = harness(&dir);
    assert!(h.text(crate::undo::UNDO_OFFER_BUTTON).is_none());
    select_by_name(&mut h, "a.txt");
    h.send(Msg::MakeLink);
    wait_for(&mut h, "link listed", |app| app.tab().len() == 3);
    assert_eq!(h.text(crate::undo::UNDO_OFFER_BUTTON).as_deref(), Some("Undo create"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(crate::undo::UNDO_OFFER_BUTTON).unwrap();
    wait_for(&mut h, "link removed", |app| app.tab().len() == 2);
    assert!(h.text(crate::undo::UNDO_OFFER_BUTTON).is_none());

    h.send(Msg::Redo);
    wait_for(&mut h, "link back", |app| app.tab().len() == 3);
    assert!(h.text(crate::undo::UNDO_OFFER_BUTTON).is_some());
    h.advance(9_000);
    h.settle();
    assert!(h.text(crate::undo::UNDO_OFFER_BUTTON).is_none());
    dir.join("Link to a.txt").symlink_metadata().unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_conflict_dialog_copies_under_a_typed_name() {
    let (dir, dest) = dir_with_dest("conflict-rename");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    assert_eq!(
        h.app().conflicting().map(|t| t.rename_to.clone()).as_deref(),
        Some("a (1).txt"),
        "a free name is suggested"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.rect("conflict-name").unwrap_err();
    h.click("conflict-other-name").unwrap();
    h.settle();
    h.send(Msg::ConflictRenameEdited(asking(&h), "a.txt".to_owned()));
    h.settle();
    assert!(
        !h.is_enabled("conflict-rename").unwrap(),
        "the existing name is refused"
    );
    for refused in ["", "a.txt", "x/y"] {
        h.send(Msg::ConflictRenameEdited(asking(&h), refused.to_owned()));
        h.settle();
        h.click("conflict-name").unwrap();
        h.press_key(Key::Enter, Modifiers::NONE).unwrap();
        h.settle();
        let asking = h.app().conflicting().map(|t| t.rename_to.clone());
        assert_eq!(
            asking.as_deref(),
            Some(refused),
            "Enter answers no more than the button"
        );
    }
    h.send(Msg::ConflictRenameEdited(asking(&h), "copied.txt".to_owned()));
    h.settle();
    h.click("conflict-rename").unwrap();
    wait_for(&mut h, "done", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("copied.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_over_a_folder_asks_to_merge_keep_both_or_skip() {
    let (dir, dest) = dir_with_dest("conflict-merge");
    let photos = dir.join("photos");
    fs::create_dir(&photos).unwrap();
    fs::write(photos.join("new.jpg"), b"new").unwrap();
    fs::create_dir(dest.join("photos")).unwrap();
    fs::write(dest.join("photos/old.jpg"), b"old").unwrap();
    let mut h = harness(&dir);
    let row = h.app().tab().entries().position(|e| e.name() == "photos").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::Copy);
    go(&mut h, &dest);

    h.send(Msg::Paste);
    wait_for(&mut h, "merge question", |app| app.conflicting().is_some());
    assert_eq!(h.text("conflict-replace-label").as_deref(), Some("Merge"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert!(
        !dest.join("photos/new.jpg").exists(),
        "nothing is copied before the answer"
    );
    h.click("conflict-both").unwrap();
    wait_for(&mut h, "copy beside", |app| app.transfers.is_empty());
    assert!(dest.join("photos (1)/new.jpg").exists());
    assert!(!dest.join("photos/new.jpg").exists());

    h.send(Msg::Paste);
    wait_for(&mut h, "merge question", |app| app.conflicting().is_some());
    h.click("conflict-replace").unwrap();
    wait_for(&mut h, "merged", |app| app.transfers.is_empty());
    assert!(dest.join("photos/new.jpg").exists() && dest.join("photos/old.jpg").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_conflict_dialog_compares_both_files_and_names_the_newer_one() {
    use std::time::{Duration, SystemTime};
    let (dir, dest) = dir_with_dest("conflict-sides");
    fs::write(dest.join("a.txt"), b"old file, longer").unwrap();
    let day_ago = SystemTime::now() - Duration::from_hours(24);
    fs::File::options()
        .write(true)
        .open(dest.join("a.txt"))
        .unwrap()
        .set_modified(day_ago)
        .unwrap();
    let mut h = harness(&dir);
    select_by_name(&mut h, "a.txt");
    h.send(Msg::Copy);
    go(&mut h, &dest);
    h.send(Msg::Paste);
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    h.settle();
    assert_eq!(h.text("conflict-existing-size").as_deref(), Some("16 B"));
    assert_eq!(h.text("conflict-incoming-size").as_deref(), Some("5 B"));
    assert_eq!(h.text("conflict-existing-age").as_deref(), Some("Older"));
    assert_eq!(h.text("conflict-incoming-age").as_deref(), Some("Newer"));
    assert_eq!(h.text("transfer-title").as_deref(), Some("Replace file \"a.txt\"?"));
    for side in ["existing", "incoming"] {
        let icon = h.rect(format!("conflict-{side}-icon").as_str()).unwrap();
        assert!(icon.width > 0.0, "{side} has the file's icon");
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("conflict-skip").unwrap();
    wait_for(&mut h, "done", |app| app.transfers.is_empty() && !app.tab().loading);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_long_compression_has_an_entry_and_cancelling_it_leaves_nothing_behind() {
    let dir = fixture("archive-cancel");
    let mut h = harness(&dir);
    let mut seen = Vec::new();
    for name in ["big.7z", "big.tar.xz"] {
        // enough that the program is at work for much longer than it takes to press Cancel
        let source = dir.join("noise");
        let mut state = 1_u64;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
            (state >> 56) as u8
        })
        .take(48 << 20)
        .collect();
        fs::write(&source, noise).unwrap();
        h.send(Msg::Refresh);
        wait_for(&mut h, "listed", |app| !app.tab().loading);
        let paths = vec![source];
        crate::tests_ops::select_by_name(&mut h, "noise");
        h.send(Msg::StartCompress);
        assert_eq!(h.app().dialog, Some(crate::model::Dialog::Compress(paths)));
        h.send(Msg::DialogInput(name.to_owned()));
        h.send(Msg::DialogOk);
        wait_for(&mut h, "the entry of the job", |app| {
            app.archive_jobs.iter().any(crate::archive_jobs::ArchiveJob::shown)
        });
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        let id = h.app().archive_jobs[0].id();
        seen.push(h.text(format!("archive-{id}-label").as_str()).unwrap());
        h.click(format!("archive-{id}-cancel").as_str()).unwrap();
        wait_for(&mut h, "the end of the job", |app| app.archive_jobs.is_empty());
        assert_eq!(h.app().status_note.as_deref(), Some("Compressing cancelled"));
        assert!(h.app().error.is_none() && h.app().undo_stack.is_empty());
        let mut left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort_unstable();
        assert_eq!(left, [".hidden", "a.txt", "noise", "sub"], "{name}");
    }
    assert_eq!(seen, ["Compressing big.7z", "Compressing big.tar.xz"]);
    fs::remove_dir_all(&dir).unwrap();
}

fn asking(h: &zelazo::test::Harness<crate::model::FileManager>) -> u64 {
    h.app().conflicting().unwrap().id
}

#[test]
fn a_broken_archive_among_others_keeps_none_from_being_extracted_and_undone() {
    let dir = fixture("archive-several");
    let archives = dir.join("archives");
    fs::create_dir(&archives).unwrap();
    for name in ["one", "two", "three"] {
        let file = dir.join(format!("{name}.txt"));
        fs::write(&file, name).unwrap();
        let password = (name == "two").then_some("secret");
        let packed = crate::archive::tests::compress(&archives, &format!("{name}.7z"), &[file], password);
        assert!(packed.exists());
    }
    fs::write(archives.join("broken.zip"), b"not a zip").unwrap();
    let mut h = harness(&archives);
    h.send(Msg::SelectAll);
    h.send(Msg::Extract);
    wait_for(&mut h, "password dialog", |app| {
        matches!(app.dialog, Some(crate::model::Dialog::ExtractPassword { .. }))
    });
    assert!(archives.join("one.txt").exists() && archives.join("three.txt").exists());
    assert!(h.app().error.is_some(), "the broken one is told");
    assert_eq!(h.app().undo_stack.len(), 1, "what was extracted can be taken back");
    h.send(Msg::DialogInput("secret".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the locked one", |app| app.undo_stack.len() == 2);
    assert_eq!(fs::read(archives.join("two.txt")).unwrap(), b"two");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
