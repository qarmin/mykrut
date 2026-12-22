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
    h.send(Msg::DeleteDone(DeleteEnd {
        deleted: 0,
        removed: 7,
        cancelled: true,
        errors: Vec::new(),
    }));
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
