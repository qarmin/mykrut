use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    path_suggest::POPUP_KEY,
    tests::{fixture, harness, wait_for},
};

fn typed(h: &mut zelazo::test::Harness<crate::model::FileManager>, text: &str) {
    h.send(Msg::PathEdited(text.to_owned()));
    wait_for(h, "suggestions", |app| app.tab().suggest.text == text);
}

#[test]
fn typing_a_path_lists_matching_folders_under_the_field_and_enter_opens_the_chosen_one() {
    let dir = fixture("path-suggest");
    for name in ["photos", "projects", "music"] {
        fs::create_dir(dir.join(name)).unwrap();
    }
    let mut h = harness(&dir);
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    h.rect(POPUP_KEY).unwrap_err();
    typed(&mut h, &format!("{}/p", dir.display()));
    assert_eq!(h.text(format!("{POPUP_KEY}-0-label").as_str()).unwrap(), "photos/");
    assert_eq!(h.text(format!("{POPUP_KEY}-1-label").as_str()).unwrap(), "projects/");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().suggest.pick, Some(1));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("projects"));
    assert!(!h.app().tab().editing_path);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_click_on_a_suggestion_opens_it_and_enter_without_a_choice_opens_the_typed_text() {
    let dir = fixture("path-suggest-click");
    fs::create_dir(dir.join("music")).unwrap();
    let mut h = harness(&dir);
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    typed(&mut h, &format!("{}/", dir.display()));
    let names = h.app().tab().suggest.names.clone();
    assert_eq!(names, ["music", "sub"]);
    h.click(format!("{POPUP_KEY}-1").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    h.rect(POPUP_KEY).unwrap_err();
    typed(&mut h, &format!("{}/mu", dir.display()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().error.is_some(), "the typed text names no folder");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_slash_typed_in_the_folder_opens_the_location_field_with_it() {
    let dir = fixture("slash-location");
    let mut h = harness(&dir);
    h.press_key(Key::Char('/'), Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().tab().editing_path);
    assert_eq!(h.app().tab().path_text, "/");
    let rest = dir.join("sub").display().to_string().replacen('/', "", 1);
    h.type_text(crate::path_bar::PATH_FIELD, &rest).unwrap();
    h.settle();
    assert_eq!(h.app().tab().path_text, dir.join("sub").display().to_string());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tab_completes_the_typed_folder_and_names_the_ones_it_cannot_choose_between() {
    let dir = fixture("path-complete");
    for name in ["photos", "projects", "music"] {
        fs::create_dir(dir.join(name)).unwrap();
    }
    let mut h = harness(&dir);
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    typed(&mut h, &format!("{}/m", dir.display()));
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    let music = format!("{}/music/", dir.display());
    wait_for(&mut h, "the completion", |app| app.tab().path_text == music);
    typed(&mut h, &format!("{}/p", dir.display()));
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    wait_for(&mut h, "the candidates", |app| {
        app.status_note.as_deref() == Some("photos, projects")
    });
    let late = Msg::PathCompleted(h.app().tab().id, music, None);
    h.send(late);
    assert_eq!(
        h.app().status_note.as_deref(),
        Some("photos, projects"),
        "more was typed since"
    );
    fs::remove_dir_all(&dir).unwrap();
}
