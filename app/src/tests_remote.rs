//! Connecting to servers and unlocking disks, with answers that come late or ask for something.

use std::{fs, path::PathBuf};

use crate::{
    device_error::DeviceError,
    devices::Device,
    gio_mount::{Login, LoginAsk, MountStop, Secret},
    model::{Dialog, FileManager, Msg},
    remote::{Reached, STOP_CONNECTING},
    screens_preview::Preview,
    server_login::{Connection, USER_KEY},
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn connection(h: &H, uri: &str) -> Connection {
    Connection {
        uri: uri.into(),
        login: Login::default(),
        open_in: h.app().this_tab(),
    }
}

fn answer(connection: &Connection, result: Result<Reached, MountStop>) -> Msg {
    Msg::ServerAnswered {
        connection: Box::new(connection.clone()),
        result,
    }
}

fn folders(h: &H) -> Vec<PathBuf> {
    h.app().tabs.iter().map(|tab| tab.current.clone()).collect()
}

#[test]
fn a_slow_server_opens_in_the_tab_it_was_asked_for_in() {
    let dir = fixture("slow-server");
    let sub = dir.join("sub");
    let mut h = harness(&dir);
    let asked = connection(&h, "sftp://box/");
    h.send(Msg::NewTab);
    h.settle();
    h.send(answer(&asked, Ok(Reached::Folder(sub.clone()))));
    h.settle();
    assert_eq!(folders(&h), [sub, dir.clone()], "the tab in front is left alone");

    let asked = connection(&h, "sftp://box/");
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    let before = folders(&h);
    h.send(answer(&asked, Ok(Reached::Folder("/".into()))));
    h.settle();
    assert_eq!(folders(&h), before, "the user went on in that tab");
    assert_eq!(h.app().status_note.as_deref(), Some("Mounted box"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_disk_mounted_late_opens_in_its_tab_too() {
    let dir = fixture("slow-disk");
    let mut h = harness(&dir);
    let open_in = h.app().this_tab();
    h.send(Msg::NewTab);
    h.settle();
    h.send(Msg::DeviceMounted {
        name: "Phone".into(),
        folder: dir.join("sub"),
        open_in,
    });
    h.settle();
    assert_eq!(folders(&h), [dir.join("sub"), dir.clone()]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_login_dialog_has_the_fields_the_server_asks_for_and_keeps_what_was_typed() {
    let dir = fixture("server-login");
    let mut h = harness(&dir);
    let ask = LoginAsk {
        message: "Enter user and password for share on nas:".into(),
        user: Some("rafal".into()),
        domain: Some("WORKGROUP".into()),
        refused: false,
    };
    let first = connection(&h, "smb://nas/share");
    h.send(answer(&first, Err(MountStop::Login(ask.clone()))));
    h.settle();
    assert_eq!(h.text("dialog-hint").as_deref(), Some(ask.message.as_str()));
    h.send(Msg::LoginInput(crate::server_login::LoginField::User, "me".into()));
    h.type_text(crate::dialogs::NAME_FIELD, "secret").unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let Some(Dialog::ServerLogin(login)) = h.app().dialog.clone() else {
        panic!("{:?}", h.app().dialog)
    };
    let second = login.with_password(h.app().dialog_text.clone());
    let sent = Login {
        user: Some("me".into()),
        domain: Some("WORKGROUP".into()),
        password: Some(Secret("secret".into())),
        ..Login::default()
    };
    assert_eq!(second.login, sent);
    h.send(Msg::DialogCancel);
    h.send(answer(
        &second,
        Err(MountStop::Login(LoginAsk { refused: true, ..ask })),
    ));
    h.settle();
    assert_eq!(h.text(USER_KEY).as_deref(), Some("me"));
    assert_eq!(h.app().dialog_text, "", "the password is typed again");
    assert_eq!(
        h.text(crate::password_dialog::ERROR_KEY).as_deref(),
        Some("Could not connect, check the password.")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_question_of_a_server_waits_until_the_open_dialog_is_closed() {
    let dir = fixture("server-question");
    let mut h = harness(&dir);
    h.send(Msg::StartNewFolder);
    h.send(Msg::DialogInput("Plans".into()));
    let asked = connection(&h, "sftp://box/");
    let question = MountStop::Question {
        message: "The identity of box is not known.".into(),
        choices: vec!["Log In Anyway".into(), "Cancel Login".into()],
    };
    h.send(answer(&asked, Err(question)));
    assert_eq!(h.app().dialog, Some(Dialog::NewFolder));
    assert_eq!(h.app().dialog_text, "Plans");
    h.send(Msg::DialogCancel);
    wait_for(&mut h, "the question", |app| {
        matches!(app.dialog, Some(Dialog::ServerQuestion(_)))
    });
    h.settle();
    assert!(h.rect("server-choice-1").is_err(), "giving up is what Cancel does");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("server-choice-0").unwrap();
    assert!(h.app().status().contains("Connecting to box"), "{}", h.app().status());
    assert_eq!(h.app().dialog, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_password_in_an_address_is_shown_and_kept_nowhere() {
    let dir = fixture("address-password");
    let mut h = harness(&dir);
    h.send(Msg::PathSubmit("sftp://me:s3cret@127.0.0.1:1/".into()));
    wait_for(&mut h, "the answer of gio", |app| {
        app.dialog.is_some() || app.error.is_some()
    });
    let seen = format!("{:?} {:?} {:?}", h.app().dialog, h.app().error, h.app().servers);
    assert!(!seen.contains("s3cret"), "{seen}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_passphrase_never_goes_to_another_disk_plugged_in_meanwhile() {
    let dir = fixture("unlock-gone");
    let mut h = harness(&dir);
    let locked = |name: &str, device: &str| Device {
        device: device.into(),
        name: name.into(),
        locked: true,
        ..Device::default()
    };
    let (vault, other) = (locked("Vault", "/dev/sdc1"), locked("Other", "/dev/sdb1"));
    h.send(Msg::DevicesListed(vec![vault.clone()]));
    h.send(Msg::OpenDevice(0));
    h.send(Msg::DialogInput("secret".into()));
    h.send(Msg::DevicesListed(vec![other.clone(), vault.clone()]));
    h.settle();
    assert!(
        matches!(&h.app().dialog, Some(Dialog::UnlockDevice { device, .. }) if **device == vault),
        "{:?}",
        h.app().dialog
    );
    assert_eq!(h.app().dialog_text, "secret");
    h.send(Msg::DevicesListed(vec![other]));
    h.settle();
    assert_eq!(h.app().dialog, None);
    assert_eq!(h.app().dialog_text, "");
    assert_eq!(h.app().error.as_deref(), Some("Vault is gone"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_password_is_asked_for_only_when_the_server_wants_one() {
    let dir = fixture("server-gone");
    let mut h = harness(&dir);
    let asked = connection(&h, "sftp://no-such-server/");
    h.send(answer(&asked, Err(DeviceError::HostUnknown.into())));
    h.settle();
    assert_eq!(h.app().dialog, None);
    assert_eq!(
        h.app().error.as_deref(),
        Some("no-such-server: There is no server with this name")
    );
    h.send(answer(&asked, Err(MountStop::Login(LoginAsk::default()))));
    h.settle();
    assert!(h.app().dialog.is_some());
    h.rect(USER_KEY).unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_server_that_does_not_answer_can_be_given_up() {
    let dir = fixture("give-up-server");
    let mut h = harness(&dir);
    assert!(h.app().connecting.is_empty());
    h.send(Msg::Preview(Preview::Connecting("sftp://box/".into())));
    h.settle();
    assert!(h.app().status().contains("Connecting to box"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(STOP_CONNECTING).unwrap();
    h.settle();
    assert_eq!(h.app().status_note, None);
    assert!(h.app().connecting.is_empty());
    let late = connection(&h, "sftp://box/");
    h.send(answer(&late, Err(MountStop::GivenUp)));
    h.settle();
    assert_eq!((&h.app().dialog, &h.app().error), (&None, &None));

    h.send(Msg::Preview(Preview::Connecting("sftp://box/".into())));
    h.send(answer(&late, Err(DeviceError::HostUnknown.into())));
    h.settle();
    assert!(h.app().connecting.is_empty(), "it has answered");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn all_the_right_end_of_the_status_bar_can_show_fits_in_it() {
    let dir = fixture("status-right");
    let mut h = harness(&dir);
    let done = crate::transfer::Finished {
        op: mykrut_core::Op::Copy,
        label: "3 items to Documents".into(),
        result: "Copied 3".into(),
        incomplete: false,
        first: None,
    };
    h.send(Msg::Preview(Preview::History(vec![done; 6])));
    h.send(Msg::Preview(Preview::UndoOffer(dir.join("a.txt"))));
    h.send(Msg::Preview(Preview::Connecting("sftp://demo@example.org/home".into())));
    for deleting in [false, true] {
        if deleting {
            h.send(Msg::Preview(Preview::Deleting(12)));
        }
        for width in (740..1100).step_by(7) {
            h.resize(width, 700);
            h.settle();
            assert!(h.diagnostics().unwrap().is_empty(), "{width}: {:?}", h.diagnostics());
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}
