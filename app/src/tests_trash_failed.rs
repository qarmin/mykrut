use std::{fs, os::unix::fs::PermissionsExt};

use crate::{
    model::{Dialog, Msg},
    tests::{fixture, harness, wait_for},
    trash_failed::TrashFailure,
};

#[test]
fn what_the_trash_refused_is_deleted_for_good_only_after_asking() {
    let dir = fixture("trash-failed");
    let mut h = harness(&dir);
    let failure = TrashFailure {
        left: vec![dir.join("a.txt")],
        trashed: vec![dir.join("gone.txt")],
        why: "There is no space left on the disk".to_owned(),
    };
    h.send(Msg::TrashFailed(failure.clone()));
    h.settle();
    assert_eq!(
        h.text("dialog-text").as_deref(),
        Some("There is no space left on the disk. Delete 1 item permanently instead? This cannot be undone.")
    );
    assert_eq!(
        h.app().undo_stack.len(),
        1,
        "what did go to the trash can be brought back"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-cancel").unwrap();
    h.settle();
    assert!(dir.join("a.txt").exists());

    h.send(Msg::TrashFailed(failure));
    h.settle();
    h.click("dialog-ok").unwrap();
    wait_for(&mut h, "the delete", |app| {
        app.deleting.is_empty() && app.tab().len() == 1
    });
    assert!(!dir.join("a.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn nothing_is_offered_where_a_delete_would_fail_as_well() {
    let dir = fixture("trash-denied");
    let locked = dir.join("sub");
    fs::write(locked.join("kept.txt"), "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(locked.join("probe"), "x").is_ok() {
        // root ignores permissions
        fs::remove_dir_all(&dir).unwrap();
        return;
    }
    let mut h = harness(&dir);
    h.send(Msg::TrashFailed(TrashFailure {
        left: vec![locked.join("kept.txt")],
        trashed: Vec::new(),
        why: "You do not have permission to do this".to_owned(),
    }));
    h.settle();
    assert!(h.app().dialog.is_none());
    assert_eq!(h.app().error.as_deref(), Some("You do not have permission to do this"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_question_that_comes_by_itself_waits_until_the_open_dialog_is_closed() {
    let dir = fixture("trash-failed-later");
    let mut h = harness(&dir);
    h.send(Msg::StartNewFolder);
    h.send(Msg::DialogInput("half a na".to_owned()));
    h.send(Msg::TrashFailed(TrashFailure {
        left: vec![dir.join("a.txt")],
        trashed: Vec::new(),
        why: "No room".to_owned(),
    }));
    h.send(Msg::ExtractNeedsPassword {
        archives: vec![dir.join("a.7z")],
        retry: false,
        into: None,
    });
    h.settle();
    assert_eq!(
        h.app().dialog,
        Some(Dialog::NewFolder),
        "Enter must not delete anything"
    );
    assert_eq!(h.app().dialog_text, "half a na");
    h.send(Msg::DialogCancel);
    let mut asked = Vec::new();
    for _ in 0..40 {
        h.advance(100);
        h.settle();
        if let Some(dialog) = h.app().dialog.clone() {
            asked.push(dialog);
            h.send(Msg::DialogCancel);
        }
    }
    assert!(
        matches!(
            asked.as_slice(),
            [Dialog::TrashFailed { .. }, Dialog::ExtractPassword { .. }]
                | [Dialog::ExtractPassword { .. }, Dialog::TrashFailed { .. }]
        ),
        "{asked:?}"
    );
    fs::remove_dir_all(&dir).unwrap();
}
