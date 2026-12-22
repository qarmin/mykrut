use zelazo::theme::{Scheme, Theme};

use crate::{
    model::Msg,
    tests::{fixture, harness},
    theme_mode::ThemeMode,
};

fn theme_name(h: &zelazo::test::Harness<crate::model::FileManager>) -> String {
    h.runtime().theme().name.clone()
}

#[test]
fn the_system_theme_follows_the_dark_mode_of_the_desktop_and_a_fixed_one_does_not() {
    let dir = fixture("theme-system");
    let mut h = harness(&dir);
    let (light, dark) = (Theme::light().name, Theme::dark().name);
    h.send(Msg::OpenSettings);
    h.click("set-theme-0").unwrap();
    h.settle();
    assert_eq!(h.app().theme_mode(), ThemeMode::System);
    h.runtime_mut().set_system_scheme(Some(Scheme::Light));
    h.settle();
    assert_eq!(theme_name(&h), light);
    h.runtime_mut().set_system_scheme(Some(Scheme::Dark));
    h.settle();
    assert_eq!(theme_name(&h), dark);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SetThemeMode(ThemeMode::Light));
    h.settle();
    assert_eq!(theme_name(&h), light);
    h.runtime_mut().set_system_scheme(Some(Scheme::Dark));
    h.settle();
    assert_eq!(theme_name(&h), light, "a fixed theme ignores the desktop");
    assert!(!h.app().dark_theme);

    h.click("set-accent").unwrap();
    h.settle();
    assert!(h.app().system_accent);
    assert!(h.app().theme_choice().follows_accent());
    h.send(Msg::SetSystemAccent(false));
    h.send(Msg::SetThemeMode(ThemeMode::Dark));
    h.settle();
    std::fs::remove_dir_all(&dir).unwrap();
}
