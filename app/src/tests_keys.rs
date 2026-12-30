use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    command::Command,
    model::Msg,
    settings_ui::SettingsPage,
    tests::{fixture, harness},
};

#[test]
fn a_shortcut_changed_in_the_settings_runs_its_command_and_resets_to_the_built_in_keys() {
    let dir = fixture("keys-edit");
    let mut h = harness(&dir);
    h.send(Msg::OpenSettings);
    h.send(Msg::SettingsPage(SettingsPage::Shortcuts));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let split = Command::bindable().position(|c| c == Command::ToggleSplit).unwrap();

    h.click(format!("set-key-{split}-change").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().shortcut_edit.capturing, Some(Command::ToggleSplit));
    h.press_key(Key::Char('a'), Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        h.app().shortcut_edit.capturing,
        Some(Command::ToggleSplit),
        "a plain letter is refused"
    );
    let chord = Modifiers {
        ctrl: true,
        alt: true,
        ..Modifiers::NONE
    };
    h.press_key(Key::F(12), chord).unwrap();
    h.settle();
    assert_eq!(h.app().shortcut_edit.capturing, None);
    assert_eq!(
        h.app().keymap.chord_for(Command::ToggleSplit).as_deref(),
        Some("Ctrl+Alt+F12")
    );
    let file = crate::bookmarks::config_dir()
        .unwrap()
        .join(crate::keymap::SHORTCUTS_FILE);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("\"Ctrl+Alt+F12\" = \"split-view\"")
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click(format!("set-key-{split}-change").as_str()).unwrap();
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().settings_open, "Escape only ends the capture");
    assert_eq!(h.app().shortcut_edit.capturing, None);

    h.send(Msg::CloseSettings);
    h.settle();
    assert!(h.app().split.is_none());
    h.press_key(Key::F(12), chord).unwrap();
    h.settle();
    assert!(h.app().split.is_some(), "the new keys open the split view");

    h.send(Msg::OpenSettings);
    h.click(format!("set-key-{split}-change").as_str()).unwrap();
    h.press_key(
        Key::Delete,
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    )
    .unwrap();
    h.settle();
    assert!(
        format!("{:?}", h.tree().unwrap()).contains("instead of Delete permanently"),
        "a built-in key outside the menu bar is told as well"
    );
    h.click(format!("set-key-{split}-reset").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().keymap.chord_for(Command::ToggleSplit), None);
    assert!(!fs::read_to_string(&file).unwrap().contains("split-view"));
    fs::remove_dir_all(&dir).unwrap();
}
