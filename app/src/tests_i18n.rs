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
