use zelazo::{
    scene::Op,
    theme::{Scheme, Theme},
};

use crate::{
    look::Look,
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

#[test]
fn monochrome_icons_are_dark_on_the_light_theme() {
    const MONO_PREFIX: &str = "m-";
    const DARK_ENOUGH: f64 = 0.4;
    let dir = fixture("theme-icons");
    let mut h = harness(&dir);
    h.send(Msg::SetThemeMode(ThemeMode::Light));
    h.settle();
    let (list, _) = h.display_list().unwrap();
    let tints: Vec<_> = list
        .commands
        .iter()
        .filter_map(|command| match &command.op {
            Op::Image { source, tint, .. } if source.contains(MONO_PREFIX) => Some((source.clone(), *tint)),
            _ => None,
        })
        .collect();
    assert!(!tints.is_empty());
    for (source, tint) in tints {
        assert!(
            tint.relative_luminance() < DARK_ENOUGH,
            "{source} is drawn in {}",
            tint.to_hex()
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_style_is_picked_in_the_settings_and_kept_beside_the_theme_mode() {
    let dir = fixture("theme-look");
    let mut h = harness(&dir);
    let mut seen = Vec::new();
    h.send(Msg::OpenSettings);
    for (index, look) in Look::ALL.into_iter().enumerate() {
        h.click(format!("set-look-{index}").as_str()).unwrap();
        h.settle();
        assert_eq!(h.app().look, look);
        assert_eq!(crate::settings::load().look, look.name());
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            h.send(Msg::SetThemeMode(mode));
            h.settle();
            seen.push(h.runtime().theme().color["accent"].to_hex());
        }
        assert!(h.diagnostics().unwrap().is_empty(), "{look:?}: {:?}", h.diagnostics());
    }
    let count = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(
        seen.len(),
        count,
        "every style has its own accent, dark and light: {seen:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
