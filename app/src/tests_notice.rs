use std::fs;

use mykrut_core::Op;

use crate::{
    deleting::DeleteEnd,
    model::Msg,
    notice::Notice,
    tests::{fixture, harness, wait_for},
};

#[test]
fn a_copy_that_ends_while_the_window_is_in_the_background_notifies_the_desktop() {
    let dir = fixture("notice-copy");
    let dest = dir.join("sub");
    let mut h = harness(&dest);
    let paste = |h: &mut zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        fs::write(dir.join(name), b"x").unwrap();
        h.send(Msg::PasteFilesInto(
            h.app().tab().current.clone(),
            vec![dir.join(name)],
            Op::Copy,
        ));
        wait_for(h, "paste", |app| app.transfers.is_empty() && !app.tab().loading);
    };
    paste(&mut h, "1.txt");
    assert_eq!(h.app().last_notice, None, "the status bar tells a focused window");

    h.set_window_focused(false);
    h.settle();
    paste(&mut h, "2.txt");
    let notice = h.app().last_notice.clone().expect("a notification");
    assert_eq!(notice.title, "Copying finished");
    assert!(notice.body.starts_with("2.txt to sub\n"), "{notice:?}");

    h.set_window_focused(true);
    h.settle();
    assert_eq!(h.app().last_notice, None, "coming back to the window clears it");
    paste(&mut h, "3.txt");
    assert_eq!(h.app().last_notice, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cancelled_delete_in_the_background_says_it_stopped() {
    let dir = fixture("notice-delete");
    let mut h = harness(&dir);
    h.set_window_focused(false);
    h.send(Msg::DeleteDone(
        0,
        DeleteEnd {
            deleted: 0,
            removed: 7,
            cancelled: true,
            errors: Vec::new(),
        },
    ));
    h.settle();
    assert_eq!(
        h.app().last_notice,
        Some(Notice {
            title: "Deleting stopped".to_owned(),
            body: "Deleting cancelled after 7 items".to_owned(),
        })
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn compressing_and_extracting_in_the_background_notify_the_desktop() {
    let dir = fixture("notice-archive");
    fs::write(dir.join("one.txt"), b"one").unwrap();
    let mut h = harness(&dir);
    h.set_window_focused(false);
    h.settle();
    crate::tests_ops::select_by_name(&mut h, "one.txt");
    h.send(Msg::StartCompress);
    h.settle();
    h.send(Msg::DialogInput("pack.zip".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "compressed", |app| {
        app.last_notice.is_some() && !app.tab().loading
    });
    assert_eq!(
        h.app().last_notice,
        Some(Notice {
            title: "Compressing finished".to_owned(),
            body: "Archive created".to_owned(),
        })
    );

    h.set_window_focused(true);
    h.settle();
    h.set_window_focused(false);
    h.settle();
    crate::tests_ops::select_by_name(&mut h, "pack.zip");
    h.send(Msg::Extract);
    wait_for(&mut h, "extracted", |app| {
        app.last_notice.is_some() && !app.tab().loading
    });
    assert_eq!(
        h.app().last_notice,
        Some(Notice {
            title: "Extracting finished".to_owned(),
            body: "Extracted 1 item".to_owned(),
        })
    );

    fs::write(dir.join("broken.zip"), b"not a zip").unwrap();
    h.send(Msg::Refresh);
    wait_for(&mut h, "listed", |app| !app.tab().loading);
    h.set_window_focused(true);
    h.settle();
    h.set_window_focused(false);
    h.settle();
    crate::tests_ops::select_by_name(&mut h, "broken.zip");
    h.send(Msg::Extract);
    wait_for(&mut h, "failed", |app| app.last_notice.is_some());
    assert_eq!(
        h.app().last_notice.as_ref().map(|n| n.title.as_str()),
        Some("Extracting failed")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_note_stays_with_the_folder_it_is_about() {
    let dir = fixture("note-folder");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::Copy);
    h.settle();
    let note = h.app().status_note.clone().expect("copying is told");
    h.click("t0-row-0").unwrap();
    h.settle();
    assert_eq!(h.app().status_note, Some(note), "a click in the folder keeps it");
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    assert_eq!(h.app().status_note, None);
    std::fs::remove_dir_all(&dir).unwrap();
}
