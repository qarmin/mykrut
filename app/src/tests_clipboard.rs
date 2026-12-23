use std::fs;

use mykrut_core::Op;
use zelazo::{
    app::{ClipboardAction, ClipboardFiles},
    test::Harness,
};

use crate::{
    model::{Dialog, FileManager, Msg},
    tests::{fixture, harness, wait_for},
};

/// Another program puts `file` on the clipboard.
fn set_system_files(h: &mut Harness<FileManager>, file: &std::path::Path, action: ClipboardAction) {
    h.runtime_mut()
        .platform()
        .set_clipboard_files(&ClipboardFiles::new(vec![file.to_path_buf()], action));
}

#[test]
fn files_from_the_system_clipboard_are_pasted_into_the_current_folder() {
    let dir = fixture("system-paste");
    let dest = dir.join("sub");
    let mut h = harness(&dest);
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt"), dir.join("missing.txt")],
        Op::Copy,
    ));
    wait_for(&mut h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    assert!(!dest.join("missing.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_window_title_follows_the_current_folder() {
    let dir = fixture("title");
    let dest = dir.join("sub");
    let mut h = harness(&dir);
    h.runtime_mut().take_title();
    h.send(Msg::Go(dest));
    h.settle();
    let title = h.runtime_mut().take_title();
    assert_eq!(
        title,
        Some(format!("{} - mykrut", h.app().tab_window_title(h.app().tab())))
    );
    assert_eq!(h.runtime_mut().take_title(), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_cut_in_another_program_are_moved_and_a_cut_here_is_pasted_once() {
    let dir = fixture("system-cut");
    let dest = dir.join("sub");
    let mut h = harness(&dest);
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt")],
        Op::Move,
    ));
    wait_for(&mut h, "cut paste", |app| {
        app.transfers.is_empty() && !app.tab().loading
    });
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"hello");
    assert!(!dir.join("a.txt").exists());

    h.send(Msg::Go(dir.clone()));
    wait_for(&mut h, "parent", |app| !app.tab().loading);
    crate::screens::select(&mut h, &["sub"]);
    h.send(Msg::Cut);
    assert!(h.app().clipboard.is_some());
    fs::create_dir(dir.join("other")).unwrap();
    h.send(Msg::PasteInto(dir.join("other")));
    h.settle();
    assert!(h.app().clipboard.is_none(), "a cut is pasted only once");
    wait_for(&mut h, "cut move", |app| app.transfers.is_empty());
    assert!(dir.join("other/sub/a.txt").exists());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_second_copy_runs_while_the_first_waits_for_an_answer() {
    let dir = fixture("two-transfers");
    let first_dest = dir.join("sub");
    let second_dest = dir.join("other");
    fs::create_dir(&second_dest).unwrap();
    fs::write(first_dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&first_dest);
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt")],
        Op::Copy,
    ));
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    assert!(
        h.rect("transfer-1-bar").is_ok(),
        "the waiting copy has its entry in the panel"
    );
    h.send(Msg::Go(second_dest.clone()));
    wait_for(&mut h, "second folder", |app| !app.tab().loading);
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt")],
        Op::Copy,
    ));
    wait_for(&mut h, "second copy", |app| {
        app.transfers.len() == 1 && second_dest.join("a.txt").exists()
    });
    assert_eq!(
        h.app().transfers.first().map(|t| t.id),
        Some(1),
        "the first still waits"
    );
    h.click("conflict-skip").unwrap();
    wait_for(&mut h, "first copy", |app| {
        app.transfers.is_empty() && !app.tab().loading
    });
    assert_eq!(fs::read(first_dest.join("a.txt")).unwrap(), b"old");
    assert!(
        h.rect("transfers").is_err(),
        "the panel goes away with the last transfer"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_transfer_in_the_panel_pauses_and_cancels_by_its_own_buttons() {
    let dir = fixture("panel-buttons");
    let dest = dir.join("sub");
    fs::write(dest.join("a.txt"), b"old").unwrap();
    let mut h = harness(&dest);
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt")],
        Op::Copy,
    ));
    wait_for(&mut h, "conflict", |app| app.conflicting().is_some());
    h.send(Msg::TransferPause(1));
    h.settle();
    assert!(h.app().transfers.first().is_some_and(|t| t.paused));
    assert_eq!(h.text("transfer-1-pause").as_deref(), Some("Resume"));
    h.send(Msg::TransferCancel(1));
    wait_for(&mut h, "cancelled", |app| app.transfers.is_empty());
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"old");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_finished_copy_is_listed_in_the_history_from_the_status_bar_until_cleared() {
    let dir = fixture("history");
    let dest = dir.join("sub");
    let mut h = harness(&dest);
    assert!(
        h.rect("status-history").is_ok_and(|r| r.width == 0.0),
        "empty slot before any copy"
    );
    h.send(Msg::PasteFilesInto(
        h.app().tab().current.clone(),
        vec![dir.join("a.txt"), dir.join("missing.txt")],
        Op::Copy,
    ));
    wait_for(&mut h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    let done = h.app().transfer_history.front().cloned().unwrap();
    assert!(
        !done.incomplete && done.result == "Copied 1 item" && done.label == "a.txt to sub",
        "{done:?}"
    );
    h.click("status-history").unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(Dialog::TransferHistory));
    h.rect("history-0-icon").unwrap();
    assert_eq!(h.text("history-0-result").unwrap(), "Copied 1 item");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::DialogCancel);
    h.send(Msg::Go(dir.clone()));
    wait_for(&mut h, "the parent", |app| !app.tab().loading);
    h.click("status-history").unwrap();
    h.click("history-0-show").unwrap();
    wait_for(&mut h, "the destination", |app| {
        app.tab().current == dest && !app.tab().loading
    });
    assert!(h.app().dialog.is_none());
    assert!(
        h.app().tab().selected.contains(&dest.join("a.txt")),
        "the copied file is selected"
    );
    h.click("status-history").unwrap();
    h.click("history-clear").unwrap();
    h.settle();
    assert!(h.app().transfer_history.is_empty() && h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn paste_into_folder_from_the_menu_of_a_folder_row_lands_inside_it() {
    let dir = fixture("paste-into");
    let mut h = harness(&dir);
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        h.app().tab().entries().position(|e| e.name() == name).unwrap()
    };
    h.click(format!("t0-row-{}", row_of(&h, "a.txt")).as_str()).unwrap();
    h.send(Msg::Copy);
    let sub = row_of(&h, "sub");
    h.click(format!("t0-row-{sub}").as_str()).unwrap();
    h.send(Msg::OpenMenu(100.0, 100.0, Some(sub)));
    h.settle();
    h.click(zelazo::test::Find::text("Paste into folder")).unwrap();
    wait_for(&mut h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dir.join("sub/a.txt")).unwrap(), b"hello");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(format!("t0-row-{}", row_of(&h, "a.txt")).as_str()).unwrap();
    h.send(Msg::OpenMenu(100.0, 100.0, Some(row_of(&h, "a.txt"))));
    h.settle();
    let menu = h.app().menu.as_ref().unwrap();
    assert!(
        !menu.actions.contains(&crate::menu::Action::PasteInto),
        "only on a folder"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn text_on_the_clipboard_is_pasted_as_a_new_file_that_undo_trashes() {
    let dir = fixture("paste-text");
    let mut h = harness(&dir);
    h.set_clipboard("some words");
    h.send(Msg::PasteFilesInto(dir.clone(), Vec::new(), Op::Copy));
    let pasted = dir.join("Pasted text.txt");
    h.settle();
    wait_for(&mut h, "pasted", |app| {
        app.tab().entries().any(|e| e.name() == "Pasted text.txt")
    });
    assert_eq!(fs::read_to_string(&pasted).unwrap(), "some words");
    assert_eq!(
        h.app().status_note.as_deref(),
        Some("Pasted the text as Pasted text.txt")
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::Undo);
    wait_for(&mut h, "undone", |_| !pasted.exists());

    h.send(Msg::PasteTextInto(dir.clone(), Some(String::new())));
    assert_eq!(h.app().status_note.as_deref(), Some("Nothing to paste"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn paste_in_the_empty_space_menu_is_enabled_by_text_copied_elsewhere() {
    let dir = fixture("paste-probe");
    let mut h = harness(&dir);
    let paste_disabled = |h: &mut zelazo::test::Harness<crate::model::FileManager>| {
        let at = h
            .app()
            .menu
            .as_ref()
            .unwrap()
            .actions
            .iter()
            .position(|a| *a == crate::menu::Action::Paste)
            .unwrap();
        !h.is_enabled(format!("context-menu-item-{at}").as_str()).unwrap()
    };
    h.send(Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    assert!(paste_disabled(&mut h));
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Close));
    h.set_clipboard("words");
    h.send(Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    assert!(!paste_disabled(&mut h));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_picture_on_the_clipboard_is_pasted_as_an_image_file_before_any_text() {
    let dir = fixture("paste-image");
    let mut h = harness(&dir);
    let png = b"\x89PNG\r\n\x1a\nfake".to_vec();
    h.set_clipboard("ignored words");
    h.set_clipboard_data("image/png", png.clone());
    h.send(Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    assert!(h.app().can_paste());
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Close));
    h.send(Msg::PasteFilesInto(dir.clone(), Vec::new(), Op::Copy));
    let pasted = dir.join("Pasted image.png");
    wait_for(&mut h, "pasted", |app| {
        app.tab().entries().any(|e| e.name() == "Pasted image.png")
    });
    assert_eq!(fs::read(&pasted).unwrap(), png);
    assert_eq!(
        h.app().status_note.as_deref(),
        Some("Pasted the image as Pasted image.png")
    );
    assert!(!dir.join("Pasted text.txt").exists());

    h.set_clipboard_data("image/jpeg", b"jpeg".to_vec());
    h.send(Msg::PasteFilesInto(dir.clone(), Vec::new(), Op::Copy));
    wait_for(&mut h, "second paste", |_| dir.join("Pasted image.jpg").exists());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_copied_in_another_program_later_win_over_those_copied_here() {
    let dir = fixture("newer-clipboard");
    let elsewhere = dir.join("elsewhere.txt");
    fs::write(&elsewhere, b"newer").unwrap();
    let mut h = harness(&dir);
    crate::screens::select(&mut h, &["a.txt"]);
    h.send(Msg::Copy);
    set_system_files(&mut h, &elsewhere, ClipboardAction::Copy);
    h.send(Msg::PasteInto(dir.join("sub")));
    h.settle();
    wait_for(&mut h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    assert_eq!(fs::read(dir.join("sub/elsewhere.txt")).unwrap(), b"newer");
    assert!(!dir.join("sub/a.txt").exists());
    assert!(h.app().clipboard.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cut_item_is_marked_until_another_program_takes_the_clipboard() {
    let dir = fixture("cut-mark");
    let mut h = harness(&dir);
    h.send(Msg::SetViewMode(crate::tab::ViewMode::Grid));
    crate::screens::select(&mut h, &["a.txt"]);
    h.send(Msg::Copy);
    h.rect("t0-cell-1-cut").unwrap_err();
    h.send(Msg::Cut);
    h.settle();
    h.rect("t0-cell-1-cut").unwrap();
    h.rect("t0-cell-0-cut").unwrap_err();
    h.send(Msg::WindowFocused(true));
    h.settle();
    h.rect("t0-cell-1-cut").unwrap();
    set_system_files(&mut h, &dir.join("sub"), ClipboardAction::Copy);
    h.send(Msg::WindowFocused(true));
    h.settle();
    h.rect("t0-cell-1-cut").unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_broken_link_is_pasted_and_an_unreachable_clipboard_falls_back_to_the_files_copied_here() {
    let dir = fixture("broken-paste");
    std::os::unix::fs::symlink("nowhere", dir.join("broken")).unwrap();
    fs::create_dir(dir.join("other")).unwrap();
    let mut h = harness(&dir);
    crate::screens::select(&mut h, &["broken"]);
    h.send(Msg::Copy);
    h.send(Msg::PasteFilesInto(dir.join("sub"), Vec::new(), Op::Copy));
    h.settle();
    wait_for(&mut h, "fallback paste", |app| {
        app.transfers.is_empty() && !app.tab().loading
    });
    dir.join("sub/broken").symlink_metadata().unwrap();
    h.send(Msg::PasteInto(dir.join("other")));
    h.settle();
    wait_for(&mut h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    dir.join("other/broken").symlink_metadata().unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn places_are_called_by_their_names_and_not_by_their_folders() {
    let home = dirs::home_dir().unwrap();
    crate::tests::isolate_cache();
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    let names = |path: &std::path::Path| {
        let tab = crate::tab::Tab::new(0, path.to_path_buf());
        (tab.title(), tab.window_title())
    };
    assert_eq!(names(&home), ("Home".to_owned(), "Home".to_owned()));
    assert_eq!(names(&trash), ("Trash".to_owned(), "Trash".to_owned()));
    assert_eq!(names(&home.join("a/b")), ("b".to_owned(), "~/a/b".to_owned()));
    assert_eq!(
        names(std::path::Path::new("/usr")),
        ("usr".to_owned(), "/usr".to_owned())
    );
    assert_eq!(names(std::path::Path::new("/")), ("/".to_owned(), "/".to_owned()));
}
