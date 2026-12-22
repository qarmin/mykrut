use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    i18n::{Language, LanguageChoice},
    model::Msg,
    tests::{fixture, harness},
};

#[test]
fn picking_polish_in_the_settings_translates_menus_and_places_at_once() {
    let dir = fixture("i18n-pick");
    let mut h = harness(&dir);
    assert_eq!(h.text("menubar-2").as_deref(), Some("View"));
    h.press_key(Key::Char(','), Modifiers::CTRL).unwrap();
    h.settle();
    let polish = LanguageChoice::all()
        .position(|c| c == LanguageChoice::Fixed(Language::Polish))
        .unwrap();
    h.click(format!("set-language-{polish}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().language, LanguageChoice::Fixed(Language::Polish));
    assert_eq!(h.text("set-pages-tab-0").as_deref(), Some("Wygląd"));
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.text("menubar-2").as_deref(), Some("Widok"));
    assert_eq!(h.text("place-0").as_deref(), Some("Katalog domowy"));
    h.send(Msg::OpenMenu(320.0, 180.0, Some(0)));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let menu = &h.app().menu.as_ref().unwrap().actions;
    assert!(!menu.is_empty());

    h.send(Msg::SetLanguage(LanguageChoice::System));
    h.settle();
    assert_eq!(h.text("menubar-2").as_deref(), Some("View"));
    assert_eq!(h.text("place-0").as_deref(), Some("Home"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn status_notes_and_properties_use_the_plural_forms_of_polish() {
    let dir = fixture("i18n-notes");
    fs::write(dir.join("b.txt"), b"bye").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetLanguage(LanguageChoice::Fixed(Language::Polish)));
    h.send(Msg::SelectAll);
    h.send(Msg::Copy);
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Skopiowano 3 elementy"));
    h.send(Msg::ShowProperties);
    h.settle();
    let props = h.app().properties.as_ref().unwrap();
    assert_eq!(props.title, "3 elementy");
    assert_eq!(props.rows.first().map(|(_, v)| v.as_str()), Some("1 katalog, 2 pliki"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SetLanguage(LanguageChoice::System));
    h.send(Msg::Copy);
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Copied 3 items"));
    fs::remove_dir_all(&dir).unwrap();
}
