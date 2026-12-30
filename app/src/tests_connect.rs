//! The dialog that connects to a server and the servers it leaves in the sidebar.

use std::fs;

use crate::{
    model::Msg,
    tests::{fixture, harness},
};

#[test]
fn connect_dialog_rejects_non_remote_text_and_servers_show_in_the_sidebar() {
    let dir = fixture("connect");
    let mut h = harness(&dir);
    h.click("place-1499").unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::ConnectServer));
    h.send(Msg::DialogInput("not a uri".to_owned()));
    h.send(Msg::DialogOk);
    h.settle();
    assert_eq!(
        h.app().dialog,
        Some(crate::model::Dialog::ConnectServer),
        "Enter keeps the dialog"
    );
    assert_eq!(h.app().dialog_text, "not a uri");
    assert!(!h.is_enabled("dialog-ok").unwrap());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn connect_dialog_protocol_buttons_set_the_scheme_and_connect_waits_for_a_server_name() {
    let dir = fixture("connect-protocols");
    let mut h = harness(&dir);
    h.send(Msg::StartConnect);
    h.settle();
    assert!(!h.is_enabled("dialog-ok").unwrap(), "no server typed yet");
    assert_eq!(
        h.text("connect-hint").as_deref(),
        Some("For example sftp://user@host/path")
    );
    h.send(Msg::DialogInput("sftp://nas/media".to_owned()));
    h.settle();
    h.click("connect-protocol-smb").unwrap();
    h.settle();
    for c in "nas".chars() {
        h.press_key(zelazo::app::Key::Char(c), zelazo::app::Modifiers::NONE)
            .unwrap();
    }
    assert!(
        h.app().dialog_text.ends_with("nas"),
        "typing goes on: {}",
        h.app().dialog_text
    );
    h.send(Msg::DialogInput(h.app().dialog_text.trim_end_matches("nas").to_owned()));
    h.settle();
    assert_eq!(h.app().dialog_text, "smb://nas/media");
    assert!(h.is_enabled("dialog-ok").unwrap());
    assert_eq!(h.text("connect-hint").as_deref(), Some("For example smb://host/share"));
    h.send(Msg::DialogInput("nas".to_owned()));
    h.settle();
    assert!(!h.is_enabled("dialog-ok").unwrap());
    assert!(h.text("connect-hint").unwrap().starts_with("Start the address"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn connect_dialog_lists_recent_servers_a_click_fills_the_address_and_a_double_click_connects() {
    let dir = fixture("connect-recent");
    crate::tests::isolate_cache();
    let mut store = crate::servers::ServerStore::default();
    store.remember(&format!("sftp://far.example.org/{}", "deep/".repeat(40)));
    store.remember("smb://nas/share");
    store.remember("sftp://me:secret@box/home");
    crate::servers::save(&store).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::StartConnect);
    h.settle();
    assert_eq!(
        h.text(crate::connect_recent::TITLE_KEY).as_deref(),
        Some("Recent servers")
    );
    assert_eq!(
        h.text("connect-recent-0-uri").as_deref(),
        Some("sftp://me@box/home"),
        "newest first, no password"
    );
    assert_eq!(h.text("connect-recent-1-uri").as_deref(), Some("smb://nas/share"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("connect-recent-1").unwrap();
    h.settle();
    assert_eq!(h.app().dialog_text, "smb://nas/share");
    assert!(h.is_enabled("dialog-ok").unwrap());
    assert!(h.app().dialog.is_some(), "a single click only fills the field");
    h.double_click("connect-recent-1").unwrap();
    h.settle();
    assert_eq!(h.app().dialog, None);
    crate::tests::wait_for(&mut h, "the answer about the share a double click connects to", |app| {
        app.dialog.is_some() || app.error.as_ref().is_some_and(|e| e.contains("share on nas"))
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn remembered_server_is_renamed_or_forgotten_from_its_dialog() {
    let dir = fixture("server_edit");
    crate::tests::isolate_cache();
    let mut store = crate::servers::ServerStore::default();
    store.remember("smb://nas/share");
    crate::servers::save(&store).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::EditServer("smb://nas/share".to_owned()));
    h.settle();
    assert_eq!(
        h.app().dialog,
        Some(crate::model::Dialog::EditServer("smb://nas/share".to_owned()))
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::DialogInput("Office NAS".to_owned()));
    h.click("dialog-ok").unwrap();
    h.settle();
    assert_eq!(
        h.app().servers.entries.first().map(|e| e.name.as_str()),
        Some("Office NAS")
    );
    h.send(Msg::EditServer("smb://nas/share".to_owned()));
    h.settle();
    h.click("dialog-forget").unwrap();
    h.settle();
    assert!(h.app().servers.entries.is_empty());
    assert_eq!(h.app().dialog, None);
    fs::remove_dir_all(&dir).unwrap();
}
