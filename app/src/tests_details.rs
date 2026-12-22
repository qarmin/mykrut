use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    tests::{fixture, harness, wait_for},
};

#[test]
fn the_details_pane_follows_the_selection_and_opens_the_item() {
    let dir = fixture("details");
    let mut h = harness(&dir);
    h.rect(crate::details_pane::DETAILS_KEY).unwrap_err();
    h.press_key(Key::F(11), Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().show_details);
    let folder = dir.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(h.text("details-title").unwrap(), folder);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SelectAll);
    h.settle();
    let count = h.app().tab().len();
    assert_eq!(h.text("details-title").unwrap(), format!("{count} items selected"));

    let row = h.app().tab().entries().position(|e| e.name() == "sub").unwrap();
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.text("details-title").unwrap(), "sub");
    assert_eq!(h.text("details-type-value").unwrap(), "Folder");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("details-open").unwrap();
    wait_for(&mut h, "sub opened", |app| app.tab().current == dir.join("sub"));

    h.press_key(Key::F(11), Modifiers::NONE).unwrap();
    h.settle();
    h.rect(crate::details_pane::DETAILS_KEY).unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}
