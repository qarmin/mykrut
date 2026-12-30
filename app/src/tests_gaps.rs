use std::fs;

use zelazo::app::Modifiers;

use crate::{
    archive::{ArchiveFormat, ExtractError},
    dialogs::COMPRESS_PASSWORD,
    menu::{Action, actions_for},
    model::{Dialog, Msg},
    tests::{fixture, harness, wait_for},
};

fn select_row(h: &mut zelazo::test::Harness<crate::model::FileManager>, name: &str, modifiers: Modifiers) {
    wait_for(h, "listing", |app| {
        !app.tab().loading && app.tab().entries().any(|e| e.name() == name)
    });
    let row = h.app().tab().entries().position(|e| e.name() == name).unwrap();
    h.send(Msg::RowDown {
        row,
        modifiers,
        clicks: 1,
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.send(Msg::RowClick(row));
    h.settle();
}

#[test]
fn copy_path_puts_the_selected_paths_on_the_text_clipboard() {
    let dir = fixture("copy-path");
    let mut h = harness(&dir);
    select_row(&mut h, "a.txt", Modifiers::NONE);
    let row = h.app().tab().entries().position(|e| e.name() == "a.txt");
    h.send(Msg::OpenMenu(120.0, 120.0, row));
    let path = h.app().menu.as_ref().unwrap().path_to(Action::CopyPath).unwrap();
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Pick(path)));
    h.settle();
    assert_eq!(h.clipboard().as_deref(), Some(dir.join("a.txt").to_str().unwrap()));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn several_selected_folders_open_in_several_tabs() {
    let dir = fixture("new-tabs");
    fs::create_dir(dir.join("sub2")).unwrap();
    let mut h = harness(&dir);
    select_row(&mut h, "sub", Modifiers::NONE);
    select_row(&mut h, "sub2", Modifiers::CTRL);
    assert_eq!(h.app().selected_folders().len(), 2);
    select_row(&mut h, "a.txt", Modifiers::CTRL);
    assert!(h.app().selected_folders().is_empty());
    select_row(&mut h, "a.txt", Modifiers::CTRL);
    h.send(Msg::OpenInNewTab);
    h.settle();
    assert_eq!(h.app().tabs.len(), 3);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn new_window_opens_the_selected_folders_or_the_current_one_from_the_menu() {
    let dir = fixture("new-window");
    fs::create_dir(dir.join("sub2")).unwrap();
    let mut h = harness(&dir);
    let opened = || crate::spawn::OPENED_WINDOWS.with(std::cell::RefCell::take);
    select_row(&mut h, "sub", Modifiers::NONE);
    select_row(&mut h, "sub2", Modifiers::CTRL);
    let index = actions_for(true, false)
        .iter()
        .position(|a| *a == Action::NewWindow)
        .unwrap();
    let row = h.app().tab().entries().position(|e| e.name() == "sub");
    h.send(Msg::OpenMenu(120.0, 120.0, row));
    h.send(Msg::MenuPick(index));
    h.settle();
    assert_eq!(opened(), [dir.join("sub"), dir.join("sub2")]);
    select_row(&mut h, "a.txt", Modifiers::NONE);
    h.send(Msg::OpenInNewWindow);
    assert_eq!(opened(), std::slice::from_ref(&dir));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_zip_made_with_a_password_asks_for_it_and_the_format_follows_the_buttons() {
    let dir = fixture("zip-password");
    let items = [dir.join("a.txt")];
    let archive = crate::archive::tests::compress(&dir, "secret.zip", &items, Some("pw"));
    assert!(matches!(
        crate::archive::tests::extract(&archive, None),
        Err(ExtractError::NeedsPassword)
    ));
    let out = crate::archive::tests::extract(&archive, Some("pw")).ok().unwrap();
    assert_eq!(fs::read(out).unwrap(), b"hello");
    let tarball = crate::archive::tests::compress(&dir, "plain.tar.gz", &items, Some("ignored"));
    assert!(crate::archive::tests::extract(&tarball, None).is_ok());

    let mut h = harness(&dir);
    select_row(&mut h, "a.txt", Modifiers::NONE);
    h.send(Msg::StartCompress);
    h.settle();
    assert!(matches!(h.app().dialog, Some(Dialog::Compress(_))));
    assert_eq!(
        h.app().dialog_text,
        "a.zip",
        "the file name without its extension, like Nautilus"
    );
    h.send(Msg::CompressFormat(ArchiveFormat::SevenZ));
    h.settle();
    assert_eq!(h.app().dialog_text, "a.7z");
    let dialog = h.rect("dialog").unwrap();
    h.type_text(COMPRESS_PASSWORD, "pw").unwrap();
    h.send(Msg::CompressFormat(ArchiveFormat::Tar));
    h.settle();
    assert_eq!(h.rect("dialog").unwrap(), dialog, "the formats stay under the pointer");
    assert_eq!(h.text(COMPRESS_PASSWORD).as_deref(), Some(""));
    h.type_text(COMPRESS_PASSWORD, "x").unwrap_err();
    h.send(Msg::CompressFormat(ArchiveFormat::Zip));
    h.settle();
    assert_eq!(h.app().compress_password, "pw", "kept for a format that takes it");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_status_bar_tells_files_from_folders_and_counts_what_a_folder_holds() {
    let dir = fixture("status-summary");
    fs::write(dir.join("sub").join("inner.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    select_row(&mut h, "sub", Modifiers::NONE);
    assert!(
        h.app().tab().status().ends_with("sub selected (containing 1 item)"),
        "{}",
        h.app().tab().status()
    );
    select_row(&mut h, "a.txt", Modifiers::CTRL);
    assert!(
        h.app()
            .tab()
            .status()
            .ends_with("1 folder selected (containing 1 item), 1 file (5 B)"),
        "{}",
        h.app().tab().status()
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_status_bar_counts_hidden_items_of_a_folder_only_while_they_are_shown() {
    let dir = fixture("status-hidden");
    fs::write(dir.join("sub").join("inner.txt"), b"x").unwrap();
    fs::write(dir.join("sub").join(".secret"), b"x").unwrap();
    let mut h = harness(&dir);
    select_row(&mut h, "sub", Modifiers::NONE);
    for (shown, words) in [
        (false, "(containing 1 item)"),
        (true, "(containing 2 items)"),
        (false, "(containing 1 item)"),
    ] {
        h.send(Msg::ShowHidden(shown));
        wait_for(&mut h, words, |app| app.tab().status().ends_with(words));
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_background_menu_sorts_and_the_grid_has_no_sort_bar() {
    let dir = fixture("grid-sort");
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    h.rect("t0-grid-sort-bar").unwrap_err();
    let group = actions_for(false, false)
        .iter()
        .position(|a| *a == Action::Group(crate::menu::Group::SortBy))
        .unwrap();
    let size = crate::listing::SortKey::MENU
        .iter()
        .position(|k| *k == crate::listing::SortKey::Size)
        .unwrap();
    h.send(Msg::OpenMenu(300.0, 300.0, None));
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Pick(vec![group, size])));
    h.settle();
    assert_eq!(h.app().tab().sort.key, crate::listing::SortKey::Size);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_network_dialog_lists_the_announced_servers() {
    use crate::network::{NetworkHost, NetworkState};
    let dir = fixture("network");
    let mut h = harness(&dir);
    h.send(Msg::StartNetwork);
    h.settle();
    assert!(matches!(h.app().dialog, Some(Dialog::Network(_))));
    wait_for(&mut h, "scan", |app| {
        !matches!(app.dialog, Some(Dialog::Network(NetworkState::Scanning)))
    });
    let hosts = vec![NetworkHost {
        name: "NAS (smb)".to_owned(),
        uri: "smb://nas.local/".to_owned(),
    }];
    h.send(Msg::NetworkScanned(Ok(hosts)));
    h.settle();
    h.rect("network-host-0").unwrap();
    assert_eq!(h.text("network-host-0-uri").unwrap(), "smb://nas.local/");
    h.rect("network-host-0-icon").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("network-connect").unwrap();
    h.settle();
    assert!(
        matches!(h.app().dialog, Some(Dialog::ConnectServer)),
        "the dialog leads to Connect to server"
    );
    h.send(Msg::StartNetwork);
    h.settle();
    assert!(h.app().dialog.is_some());
    h.click("dialog-cancel").unwrap();
    h.settle();
    assert!(h.app().dialog.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_server_without_a_named_share_leads_to_the_list_of_its_shares() {
    use crate::{
        network::{NetworkHost, NetworkState},
        screens_preview::Preview,
    };
    let dir = fixture("shares");
    let mut h = harness(&dir);
    let connection = crate::server_login::Connection {
        uri: "smb://no-such-server.invalid/".into(),
        login: crate::gio_mount::Login::default(),
        open_in: h.app().this_tab(),
    };
    h.send(Msg::ServerAnswered {
        connection: Box::new(connection),
        result: Ok(crate::remote::Reached::Server),
    });
    wait_for(&mut h, "the answer of gio", |app| {
        matches!(app.dialog, Some(Dialog::Network(NetworkState::Failed(_))))
    });
    let shares = NetworkState::Shares {
        server: "nas".into(),
        shares: vec![NetworkHost {
            name: "public".into(),
            uri: "smb://nas/public".into(),
        }],
    };
    h.send(Msg::SharesListed(shares.clone()));
    h.settle();
    assert!(
        h.rect("network-host-0").is_err(),
        "an answer nobody waits for any more is dropped"
    );
    h.send(Msg::Preview(Preview::Network(NetworkState::ReadingShares)));
    h.send(Msg::SharesListed(shares));
    h.settle();
    assert_eq!(h.text("network-host-0-name").as_deref(), Some("public"));
    assert_eq!(
        h.text("network-help").as_deref(),
        Some("Shared folders of nas. Click one to open it.")
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_reopens_in_the_view_last_chosen_in_it() {
    use crate::tab::ViewMode;

    let dir = fixture("folder-views");
    fs::create_dir_all(dir.join("photos")).unwrap();
    fs::create_dir_all(dir.join("docs")).unwrap();
    let mut h = harness(&dir);
    let open = |h: &mut zelazo::test::Harness<crate::model::FileManager>, path: std::path::PathBuf| {
        h.send(Msg::Go(path.clone()));
        wait_for(h, "listing", |app| app.tab().current == path && !app.tab().loading);
    };
    open(&mut h, dir.join("photos"));
    h.send(Msg::ToggleView);
    assert_eq!(h.app().tab().mode, ViewMode::Grid);
    open(&mut h, dir.join("docs"));
    assert_eq!(
        h.app().tab().mode,
        ViewMode::List,
        "a folder never set opens as the settings say"
    );
    h.send(Msg::SetDefaultView(ViewMode::Compact));
    open(&mut h, dir.join("photos"));
    assert_eq!(h.app().tab().mode, ViewMode::Grid);
    open(&mut h, dir.join("docs"));
    assert_eq!(h.app().tab().mode, ViewMode::Compact);
    h.send(Msg::SetViewMode(ViewMode::List));
    let saved = crate::settings::load();
    assert_eq!(
        saved.folder_views.get(&dir.join("photos").display().to_string()),
        Some(&1)
    );
    assert_eq!(saved.view_mode, ViewMode::Compact.index());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
