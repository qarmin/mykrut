use std::{path::PathBuf, time::Duration};

use zelazo::app::uri_of_path;

use crate::{
    model::Msg,
    show_request::{ShowKind, ShowRequest},
    show_service::{NAME, PATH, ShowService},
    spawn::OPENED_WINDOWS,
    tests::{fixture, harness, wait_for},
    tests_udisks::{connect, start_bus},
    udisks,
};

fn request(kind: ShowKind, paths: &[PathBuf]) -> ShowRequest {
    ShowRequest {
        kind,
        targets: paths.iter().map(|p| uri_of_path(p)).collect(),
    }
}

#[test]
fn named_files_are_selected_and_named_folders_get_tabs() {
    let dir = fixture("show");
    std::fs::write(dir.join("b.txt"), b"b").unwrap();
    std::fs::write(dir.join("c.txt"), b"c").unwrap();
    std::fs::create_dir(dir.join("other")).unwrap();
    let mut h = harness(&dir.join("sub"));
    h.send(Msg::Show(request(
        ShowKind::Open,
        &[dir.join("a.txt"), dir.join("c.txt"), dir.join("sub"), dir.join("other")],
    )));
    wait_for(&mut h, "listings", |app| app.tabs.iter().all(|t| !t.loading));
    let folders: Vec<_> = h.app().tabs.iter().map(|t| t.current.clone()).collect();
    assert_eq!(folders, [dir.clone(), dir.join("sub"), dir.join("other")]);
    assert_eq!(h.app().active, 0);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("a.txt"), dir.join("c.txt")]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn properties_are_shown_for_the_named_item() {
    let dir = fixture("show-props");
    let mut h = harness(&dir);
    h.send(Msg::Show(request(ShowKind::Properties, &[dir.join("sub")])));
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    assert_eq!(h.app().tab().current, dir);
    assert_eq!(h.app().tab().selected_paths(), [dir.join("sub")]);
    assert_eq!(h.app().properties.as_ref().map(|p| p.title.as_str()), Some("sub"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_request_of_another_program_opens_a_window_unless_this_one_was_started_for_it() {
    let dir = fixture("show-asked");
    let file = dir.join("a.txt");
    let mut h = crate::tests::harness_with(&dir.join("sub"), |app| app.awaits_request = true);
    let asked = request(ShowKind::Select, std::slice::from_ref(&file));
    h.send(Msg::ShowAsked(asked.clone()));
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    assert_eq!(h.app().tab().selected_paths(), std::slice::from_ref(&file));
    assert!(OPENED_WINDOWS.with(std::cell::RefCell::take).is_empty());
    h.send(Msg::ShowAsked(asked));
    assert_eq!(
        OPENED_WINDOWS.with(std::cell::RefCell::take),
        [PathBuf::from("--select"), PathBuf::from(uri_of_path(&file))]
    );
    h.send(Msg::ShowAsked(ShowRequest::default()));
    assert!(OPENED_WINDOWS.with(std::cell::RefCell::take).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn show_in_folder_of_another_program_arrives_over_the_bus() {
    let Some((_bus, address)) = start_bus() else {
        return;
    };
    let dir = fixture("show-bus");
    let mut h = crate::tests::harness_with(&dir.join("sub"), |app| app.awaits_request = true);
    let inbox = h.app().inbox.clone();
    let service_address: zbus::Address = address.parse().unwrap();
    let service = ShowService::start_with(move || zbus::connection::Builder::address(service_address), inbox).unwrap();
    let uri = uri_of_path(&dir.join("a.txt"));
    let owned = |address: String, call: Option<String>, wanted: bool| {
        udisks::block_on(async move {
            let client = connect(&address).await;
            let bus = zbus::fdo::DBusProxy::new(&client).await.unwrap();
            for _ in 0..100 {
                if bus.name_has_owner(NAME.try_into().unwrap()).await.unwrap() == wanted {
                    if let Some(uri) = call {
                        client
                            .call_method(Some(NAME), PATH, Some(NAME), "ShowItems", &(vec![uri], ""))
                            .await
                            .unwrap();
                    }
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            false
        })
        .unwrap()
    };
    assert!(owned(address.clone(), Some(uri), true), "the name was never taken");
    wait_for(&mut h, "selection", |app| {
        app.tab().selected_paths() == [dir.join("a.txt")]
    });
    drop(service);
    assert!(owned(address, None, false), "the name is given back");
    std::fs::remove_dir_all(&dir).unwrap();
}
