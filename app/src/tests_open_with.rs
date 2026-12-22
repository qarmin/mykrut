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
    assert_eq!(h.text("ow-label-1").unwrap(), "Media Player");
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
