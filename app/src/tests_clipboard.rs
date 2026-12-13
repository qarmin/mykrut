use std::fs;

use crate::{
    model::Msg,
    tests::{fixture, harness, wait_for},
};

#[test]
fn files_from_the_system_clipboard_are_pasted_into_the_current_folder() {
    let dir = fixture("system-paste");
    let dest = dir.join("sub");
    let mut h = harness(&dest);
    h.send(Msg::PasteFiles(vec![dir.join("a.txt"), dir.join("missing.txt")]));
    wait_for(&mut h, "paste", |app| app.transfer.is_none() && !app.tab().loading);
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
    h.send(Msg::Go(dest.clone()));
    h.settle();
    assert_eq!(
        h.runtime_mut().take_title(),
        Some(format!("{} - mykrut", dest.display()))
    );
    assert_eq!(h.runtime_mut().take_title(), None);
    fs::remove_dir_all(&dir).unwrap();
}
