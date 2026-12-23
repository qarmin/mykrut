use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    openwith::SEARCH_KEY,
    tests::{fixture, harness},
};

fn chosen_name(h: &zelazo::test::Harness<crate::model::FileManager>) -> Option<String> {
    let state = h.app().open_with.as_ref()?;
    state.chosen.and_then(|c| state.apps.get(c)).map(|a| a.name.clone())
}

/// Tests see the sample applications of `app/tests/apps`: Text Editor (recommended for text), Image Viewer, Media
/// Player, Web Browser.
#[test]
fn the_search_field_narrows_the_applications_and_the_arrows_pick_among_them() {
    let dir = fixture("openwith-search");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Text Editor"));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Image Viewer"),
        "the search field has the focus at once"
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.type_text(SEARCH_KEY, "A").unwrap();
    h.settle();
    let shown: Vec<String> = {
        let state = h.app().open_with.as_ref().unwrap();
        state.shown().iter().map(|i| state.apps[*i].name.clone()).collect()
    };
    assert_eq!(shown, ["Image Viewer", "Media Player"]);
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Image Viewer"),
        "the hidden choice moves to the first match"
    );
    assert_eq!(h.text("ow-row-1-label").unwrap(), "Media Player");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Media Player"));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Media Player"),
        "the last stays chosen"
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Image Viewer"));
    h.send(Msg::OpenWithQuery("zzz".to_owned()));
    h.settle();
    assert_eq!(h.text("ow-no-match").unwrap(), "No application matches the search");
    assert!(chosen_name(&h).is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/open_with_icons.png with icons of the machine's theme (htop, vim) for a visual check"]
fn open_with_icons_screenshot() {
    let dir = fixture("openwith-icons");
    let mut h = harness(&dir);
    let _applications = crate::tests::applications_lock();
    let apps = dirs::data_local_dir().unwrap().join("applications");
    fs::create_dir_all(&apps).unwrap();
    for (id, name, icon) in [("shot-htop", "Htop", "htop"), ("shot-vim", "GVim", "gvim")] {
        fs::write(
            apps.join(format!("{id}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true %f\nIcon={icon}\n"),
        )
        .unwrap();
    }
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    crate::tests::wait_for(&mut h, "icons", |app| {
        app.open_with
            .as_ref()
            .is_some_and(|s| s.apps.iter().any(|a| a.icon.is_some()))
    });
    h.wait_until(std::time::Duration::from_secs(2), |_| false);
    h.save_png(std::path::Path::new("../tmp/open_with_icons.png")).unwrap();
    for id in ["shot-htop", "shot-vim"] {
        fs::remove_file(apps.join(format!("{id}.desktop"))).unwrap();
    }
    fs::remove_dir_all(&dir).unwrap();
}
