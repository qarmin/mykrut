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
    let apps = dirs::data_local_dir().unwrap().join("applications");
    fs::create_dir_all(&apps).unwrap();
    let id = format!("mykrut-test-rtf-{}.desktop", std::process::id());
    fs::write(
        apps.join(&id),
        "[Desktop Entry]\nType=Application\nName=Rtf Viewer\nExec=true %f\nMimeType=application/rtf;\n",
    )
    .unwrap();
    let mut h = harness(&dir);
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
fn several_items_show_only_the_general_facts_without_tabs() {
    let dir = fixture("props-many");
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::ShowProperties);
    h.settle();
    assert_eq!(h.app().properties.as_ref().unwrap().pages(), [PropsPage::General]);
    h.rect("props-pages-tab-0").unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
