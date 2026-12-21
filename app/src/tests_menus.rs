use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use crate::{
    menu::Action,
    model::Msg,
    tests::{harness_with, test_root},
};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = test_root().join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_for_line(path: &Path) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut written = String::new();
    while !written.ends_with('\n') && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        written = fs::read_to_string(path).unwrap_or_default();
    }
    written
}

#[test]
fn a_nemo_action_shows_for_matching_items_and_runs_on_them() {
    let dir = scratch("user-action-run");
    fs::write(dir.join("a.jpg"), b"x").unwrap();
    fs::write(dir.join("notes.txt"), b"x").unwrap();
    let actions = scratch("user-action-files");
    let out = actions.join("out.txt");
    let script = actions.join("record.sh");
    fs::write(&script, format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        actions.join("rotate.nemo_action"),
        "[Nemo Action]\nName=Rotate %N\nExec=<record.sh> %F\nSelection=notnone\nExtensions=jpg;\n",
    )
    .unwrap();
    fs::write(
        actions.join("here.nemo_action"),
        "[Nemo Action]\nName=Folder action\nExec=<record.sh> %P\nSelection=none\nExtensions=any;\n",
    )
    .unwrap();
    let mut h = harness_with(&dir, |app| app.action_dirs = vec![actions.clone()]);
    crate::tests::wait_for(&mut h, "listing", |app| app.tab().entries().count() == 2);
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        h.app().tab().entries().position(|e| e.name() == name)
    };

    let txt = row_of(&h, "notes.txt");
    h.send(Msg::OpenMenu(300.0, 200.0, txt));
    assert!(h.app().menu.as_ref().unwrap().user_actions.is_empty(), "jpg only");

    let jpg = row_of(&h, "a.jpg");
    h.send(Msg::OpenMenu(300.0, 200.0, jpg));
    h.settle();
    let menu = h.app().menu.clone().unwrap();
    assert_eq!(menu.user_actions.len(), 1);
    let at = menu
        .actions
        .iter()
        .position(|a| *a == Action::RunUserAction(0))
        .unwrap();
    assert_eq!(menu.actions.get(at + 1), Some(&Action::Properties));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::MenuPick(at));
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Started Rotate a.jpg"));
    assert_eq!(wait_for_line(&out).trim(), dir.join("a.jpg").display().to_string());

    fs::remove_file(&out).unwrap();
    h.send(Msg::OpenMenu(300.0, 400.0, None));
    let menu = h.app().menu.clone().unwrap();
    let labels: Vec<&str> = menu.user_actions.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Folder action"]);
    let at = menu
        .actions
        .iter()
        .position(|a| *a == Action::RunUserAction(0))
        .unwrap();
    h.send(Msg::MenuPick(at));
    assert_eq!(wait_for_line(&out).trim(), dir.display().to_string());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&actions);
}

#[test]
fn the_menu_bar_runs_the_commands_of_the_shortcuts_and_can_be_hidden() {
    let dir = scratch("menu-bar");
    for name in ["a.txt", "b.txt", ".hidden"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = crate::tests::harness(&dir);
    crate::tests::wait_for(&mut h, "listing", |app| app.tab().entries().count() == 2);
    h.click("menubar-1").unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("menubar-1-menu-item-5").unwrap();
    h.settle();
    assert_eq!(h.app().tab().selected.len(), 2, "Edit > Select all");
    assert_eq!(h.app().menu_bar_state.open, None);
    h.click("menubar-2").unwrap();
    h.settle();
    h.click("menubar-2-menu-item-1").unwrap();
    crate::tests::wait_for(&mut h, "hidden shown", |app| app.tab().entries().count() == 3);
    h.send(Msg::SetMenuBar(false));
    h.settle();
    h.rect("menubar-0").unwrap_err();
    h.send(Msg::SetMenuBar(true));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shortcuts_of_the_user_come_before_the_built_in_ones_and_show_in_the_menu_bar() {
    let dir = scratch("own-shortcuts");
    let keymap = crate::keymap::Keymap::parse("[shortcuts]\n\"Ctrl+N\" = \"new-window\"\n\"F4\" = \"split-view\"\n");
    let mut h = harness_with(&dir, |app| app.keymap = keymap);
    h.settle();
    h.press_key(zelazo::app::Key::Char('n'), zelazo::app::Modifiers::CTRL)
        .unwrap();
    assert_eq!(
        crate::spawn::OPENED_WINDOWS.with(std::cell::RefCell::take),
        std::slice::from_ref(&dir)
    );
    assert!(h.app().dialog.is_none(), "Ctrl+N no longer starts a new file");
    h.press_key(zelazo::app::Key::F(4), zelazo::app::Modifiers::NONE)
        .unwrap();
    assert!(h.app().split.is_some());
    h.click("menubar-0").unwrap();
    h.settle();
    let tree = h.tree().unwrap();
    assert!(format!("{tree:?}").contains("Ctrl+N"));
    let _ = fs::remove_dir_all(&dir);
}

