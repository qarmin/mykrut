use std::fs;

use crate::{
    model::Msg,
    props_tabs::{PropsMsg, PropsPage},
    tests::{fixture, harness, wait_for},
};

/// The tab keys of the Properties dialog follow the order of `Properties::pages`.
fn tab_key(h: &zelazo::test::Harness<crate::model::FileManager>, page: PropsPage) -> String {
    let pages = h.app().properties.as_ref().unwrap().pages();
    let index = pages.iter().position(|p| *p == page).unwrap();
    format!("props-pages-tab-{index}")
}

#[test]
fn the_checksum_tab_hashes_the_file_and_compares_a_pasted_digest() {
    let dir = fixture("props-sum");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let key = tab_key(&h, PropsPage::Checksum);
    h.click(key.as_str()).unwrap();
    let digest = |app: &crate::model::FileManager| {
        app.properties
            .as_ref()
            .and_then(|p| p.checksum.digest().map(str::to_owned))
    };
    wait_for(&mut h, "sha-256", |app| digest(app).is_some());
    assert_eq!(
        digest(h.app()).unwrap(),
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
    h.click("props-algo-0").unwrap();
    wait_for(&mut h, "md5", |app| digest(app).is_some());
    assert_eq!(digest(h.app()).unwrap(), "5d41402abc4b2a76b9719d911017c592");
    h.type_text("props-compare", "5D41402ABC4B2A76B9719D911017C592  a.txt")
        .unwrap();
    h.settle();
    assert_eq!(h.text("props-compare-result").unwrap(), "The checksums match");
    h.send(Msg::Props(PropsMsg::Compare("5d41".to_owned())));
    h.settle();
    assert_eq!(h.text("props-compare-result").unwrap(), "The checksums differ");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_open_with_tab_sets_the_default_application_of_the_type() {
    let dir = fixture("props-apps");
    fs::write(dir.join("b.rtf"), "{\\rtf1}").unwrap();
    let mut h = harness(&dir);
    // After the harness: it points XDG_DATA_HOME into the test folder.
    let _applications = crate::tests::applications_lock();
    let apps = dirs::data_local_dir().unwrap().join("applications");
    fs::create_dir_all(&apps).unwrap();
    let id = format!("mykrut-test-rtf-{}.desktop", std::process::id());
    fs::write(
        apps.join(&id),
        "[Desktop Entry]\nType=Application\nName=Rtf Viewer\nExec=true %f\nMimeType=application/rtf;\n",
    )
    .unwrap();
    let row = h.app().tab().entries().position(|e| e.name() == "b.rtf").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let key = tab_key(&h, PropsPage::OpenWith);
    h.click(key.as_str()).unwrap();
    h.settle();
    let index = {
        let apps = h.app().properties.as_ref().unwrap().apps.as_ref().unwrap();
        apps.list.iter().position(|a| a.id == id).unwrap()
    };
    h.click(format!("props-app-{index}").as_str()).unwrap();
    h.click("props-set-default").unwrap();
    h.settle();
    assert_eq!(
        crate::default_app::default_desktop_id("application/rtf").as_deref(),
        Some(id.as_str())
    );
    assert_eq!(
        h.text("props-apps-current").unwrap(),
        "Rtf Viewer opens application/rtf files"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_file(apps.join(&id)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn several_items_show_the_general_facts_and_the_permissions() {
    let dir = fixture("props-many");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::ShowProperties);
    h.settle();
    assert_eq!(
        h.app().properties.as_ref().unwrap().pages(),
        [PropsPage::General, PropsPage::Permissions]
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_s_permissions_go_down_to_its_content_when_asked() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("props-enclosed");
    let sub = dir.join("sub");
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(sub.join("doc.txt"), b"x").unwrap();
    fs::set_permissions(sub.join("doc.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(sub.join("run.sh"), b"x").unwrap();
    fs::set_permissions(sub.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let mut h = harness(&dir);
    h.click("t0-row-0").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let key = tab_key(&h, PropsPage::Permissions);
    h.click(key.as_str()).unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("perm-2-4").unwrap();
    h.click("props-enclosed").unwrap();
    h.settle();
    assert_eq!(h.app().properties.as_ref().unwrap().enclosed, Some(true));
    h.click("props-chmod").unwrap();
    wait_for(&mut h, "the tree changed", |_| mode(&sub.join("run.sh")) == 0o751);
    assert_eq!(mode(&sub), 0o751);
    assert_eq!(mode(&sub.join("doc.txt")), 0o640);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_s_permissions_tab_has_no_enclosed_choice() {
    let dir = fixture("props-no-enclosed");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    assert_eq!(h.app().properties.as_ref().unwrap().enclosed, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn several_files_get_the_toggled_bits_and_keep_their_own_others() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("props-multi-chmod");
    let doc = dir.join("doc.txt");
    let run = dir.join("run.sh");
    fs::write(&doc, b"x").unwrap();
    fs::set_permissions(&doc, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(&run, b"x").unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let mut h = harness(&dir);
    wait_for(&mut h, "listing", |app| {
        app.tab().entries().any(|e| e.name() == "run.sh")
    });
    h.send(Msg::SelectAll);
    h.send(Msg::ShowProperties);
    h.settle();
    let key = tab_key(&h, PropsPage::Permissions);
    h.click(key.as_str()).unwrap();
    h.settle();
    h.rect("props-chmod-note").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("perm-1-2").unwrap();
    h.click("props-chmod").unwrap();
    wait_for(&mut h, "both changed", |_| mode(&doc) == 0o664 && mode(&run) == 0o775);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_empty_space_menu_and_ctrl_i_without_a_selection_show_the_properties_of_the_folder() {
    let dir = fixture("props-folder");
    let mut h = harness(&dir);
    h.send(Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    let at = actions
        .iter()
        .position(|a| *a == crate::menu::Action::FolderProperties)
        .unwrap();
    assert_eq!(at, actions.len() - 1, "the last entry, as in Nautilus");
    h.send(Msg::MenuPick(at));
    h.settle();
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    let title =
        |h: &zelazo::test::Harness<crate::model::FileManager>| h.app().properties.as_ref().map(|p| p.title.clone());
    assert!(title(&h).is_some_and(|t| t.contains(&name)), "{:?}", title(&h));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::CloseProperties);
    h.send(Msg::ShowProperties);
    h.settle();
    assert!(
        title(&h).is_some_and(|t| t.contains(&name)),
        "Ctrl+I with nothing selected"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_open_button_of_the_location_line_shows_a_search_hit_in_its_folder() {
    let dir = fixture("props-location");
    fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    fs::write(dir.join("sub/deeper/Needle.txt"), b"x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SearchOpen);
    h.send(Msg::SearchEdited("needle".to_owned()));
    wait_for(&mut h, "search", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching) && app.tab().len() == 1
    });
    h.click("t0-row-0").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let folder = dir.join("sub/deeper");
    assert_eq!(h.text("prop-location-value"), Some(folder.display().to_string()));
    assert_eq!(h.text("prop-0-name").as_deref(), Some("Type"), "Location follows Type");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("prop-location-open").unwrap();
    wait_for(&mut h, "folder of the hit", |app| {
        app.tab().search.is_none() && !app.tab().loading && app.tab().selected.len() == 1
    });
    assert!(h.app().properties.is_none());
    let tab = h.app().tab();
    assert_eq!(tab.current, folder);
    assert_eq!(tab.entry(tab.cursor.unwrap()).unwrap().name(), "Needle.txt");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_general_tab_heads_with_the_item_and_a_folder_shows_its_free_space() {
    let dir = fixture("props-header");
    let mut h = harness(&dir);
    h.click("t0-row-0").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    assert_eq!(h.text("props-header-name").unwrap(), "sub");
    assert_eq!(h.text("props-header-kind").unwrap(), "Folder");
    h.rect("props-header-icon").unwrap();
    let free = h.text("prop-free-value").unwrap();
    assert!(free.contains(" free of "), "{free}");
    h.rect("prop-free-usage").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::CloseProperties);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let kind = h.text("props-header-kind").unwrap();
    assert!(kind.ends_with(", 5 B"), "{kind}");
    assert!(h.text("prop-free-value").is_none(), "a file shows no free space");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_with_an_unreadable_folder_inside_says_so_in_its_total() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("props-unreadable");
    let locked = dir.join("sub/locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("secret.txt"), b"x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let mut h = harness(&dir);
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "sub"))
        .unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::ShowProperties);
    wait_for(&mut h, "the count", |app| {
        app.properties.as_ref().is_some_and(|p| !p.counting)
    });
    h.settle();
    let total = h.text("prop-total-value").unwrap_or_default();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(total.ends_with("(some contents unreadable)"), "{total}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn rename_in_properties_closes_them_and_opens_the_rename_popover_of_that_item() {
    use crate::model::Dialog;
    let dir = fixture("props-rename");
    let mut h = harness(&dir);
    h.send(Msg::ShowProperties);
    h.settle();
    assert!(h.app().properties.is_some(), "the folder shown, with nothing selected");
    h.rect("props-header-rename").unwrap_err();
    h.send(Msg::CloseProperties);
    let row = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    h.click("props-header-rename").unwrap();
    assert!(h.app().properties.is_none());
    assert!(matches!(&h.app().dialog, Some(Dialog::Rename(path)) if *path == dir.join("a.txt")));
    assert_eq!(h.app().dialog_text, "a.txt");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_long_name_without_spaces_stays_inside_the_properties_dialog() {
    let dir = fixture("props-long-name");
    fs::write(dir.join(format!("{}.txt", "x".repeat(200))), b"x").unwrap();
    let mut h = harness(&dir);
    let index = h
        .app()
        .tab()
        .entries()
        .position(|e| e.name().starts_with("xxx"))
        .unwrap();
    h.click(format!("t0-row-{index}").as_str()).unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    let (name, dialog) = (h.rect("props-header-name").unwrap(), h.rect("properties").unwrap());
    assert!(name.x + name.width <= dialog.x + dialog.width);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
