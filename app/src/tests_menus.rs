use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    ir::CheckState,
    test::Harness,
    widgets::MenuInput,
};

use crate::{
    menu::Action,
    model::{FileManager, Msg},
    tests::{fixture, harness, harness_with, test_root},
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
fn an_action_for_the_sidebar_shows_in_the_menu_of_a_bookmark_and_a_crumb_with_its_own_icon() {
    let dir = scratch("side-action");
    fs::create_dir(dir.join("docs")).unwrap();
    let actions = scratch("side-action-files");
    let out = actions.join("out.txt");
    let script = actions.join("record.sh");
    fs::write(&script, format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        actions.join("mark.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>"#,
    )
    .unwrap();
    fs::write(
        actions.join("side.nemo_action"),
        "[Nemo Action]\nName=Scan %N\nIcon-Name=<mark.svg>\nExec=<record.sh> %F %P\nSelection=s\nExtensions=dir;\nConditions=sidebar-only;\n",
    )
    .unwrap();
    let mut h = harness_with(&dir, |app| app.action_dirs = vec![actions.clone()]);
    crate::tests::wait_for(&mut h, "listing", |app| app.tab().entries().count() == 1);
    h.send(Msg::OpenMenu(300.0, 200.0, Some(0)));
    assert!(h.app().menu.as_ref().unwrap().user_actions.is_empty(), "sidebar only");

    let docs = dir.join("docs");
    let entry = crate::side_menu::SideEntry::Bookmark(docs.clone());
    for open in [
        Msg::CrumbMenu(300.0, 200.0, docs.clone()),
        Msg::SideMenu(20.0, 200.0, entry),
    ] {
        h.send(open);
        h.settle();
        let menu = h.app().menu.clone().unwrap();
        let at = menu
            .actions
            .iter()
            .position(|a| *a == Action::RunUserAction(0))
            .unwrap();
        assert_ne!(at + 1, menu.actions.len(), "Properties or Remove bookmark stays last");
        let icon = h.node_json(format!("context-menu-item-{at}-icon").as_str()).unwrap();
        assert!(icon.to_string().contains("mark.svg"), "{icon}");
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::MenuPick(at));
        h.settle();
        assert_eq!(h.app().status_note.as_deref(), Some("Started Scan docs"));
        assert_eq!(
            wait_for_line(&out).trim(),
            format!("{} {}", docs.display(), dir.display())
        );
        fs::remove_file(&out).unwrap();
    }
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
    let select_all = crate::command::Command::SelectAll;
    let at = crate::menu_bar_ui::EDIT.iter().position(|c| *c == select_all).unwrap();
    h.click(format!("menubar-1-menu-item-{at}").as_str()).unwrap();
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
    let keymap = crate::keymap::Keymap::parse("[shortcuts]\n\"Ctrl+N\" = \"new-file\"\n\"F4\" = \"split-view\"\n");
    let mut h = harness_with(&dir, |app| app.keymap = keymap);
    h.settle();
    h.press_key(zelazo::app::Key::Char('n'), zelazo::app::Modifiers::CTRL)
        .unwrap();
    assert!(crate::spawn::OPENED_WINDOWS.with(std::cell::RefCell::take).is_empty());
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::NewFile));
    h.send(Msg::DialogCancel);
    let item = |command: crate::command::Command| command.item(h.app()).shortcut;
    assert_eq!(item(crate::command::Command::NewWindow), None, "the key was given away");
    h.send(Msg::OpenMenu(300.0, 300.0, None));
    h.settle();
    assert!(
        format!("{:?}", h.tree().unwrap()).contains("Ctrl+N"),
        "the menu of the folder tells the new key"
    );
    h.send(Msg::Menu(zelazo::widgets::MenuInput::Close));
    h.press_key(zelazo::app::Key::F(4), zelazo::app::Modifiers::NONE)
        .unwrap();
    assert!(h.app().split.is_some());
    h.click("menubar-0").unwrap();
    h.settle();
    let tree = h.tree().unwrap();
    assert!(format!("{tree:?}").contains("Ctrl+N"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_open_with_submenu_lists_the_applications_of_the_type_and_starts_one() {
    let dir = scratch("open-with-submenu");
    fs::write(dir.join("doc.rtf"), b"x").unwrap();
    fs::create_dir(dir.join("folder")).unwrap();
    let mut h = harness_with(&dir, |_| {});
    // After the harness: it points XDG_DATA_HOME into the test folder.
    let _applications = crate::tests::applications_lock();
    let apps = dirs::data_local_dir().unwrap().join("applications");
    fs::create_dir_all(&apps).unwrap();
    let id = format!("mykrut-test-menu-rtf-{}.desktop", std::process::id());
    let copy = dir.join("launched.rtf");
    fs::write(
        apps.join(&id),
        format!(
            "[Desktop Entry]\nType=Application\nName=Rtf Copier\nExec=cp %f {}\nMimeType=application/rtf;\n",
            copy.display()
        ),
    )
    .unwrap();
    let row = h.app().tab().entries().position(|e| e.name() == "doc.rtf").unwrap();
    h.send(Msg::OpenMenu(300.0, 100.0, Some(row)));
    h.settle();
    let menu = h.app().menu.as_ref().unwrap();
    let group = Action::Group(crate::menu::Group::OpenWith);
    let at = menu
        .actions
        .iter()
        .position(|a| *a == group)
        .unwrap_or_else(|| panic!("{:?}", menu.actions));
    assert!(!menu.actions.contains(&Action::OpenWith));
    let app = menu.apps.iter().position(|a| a.id == id).unwrap();
    let children = crate::menu::Group::OpenWith.children(menu);
    assert_eq!(children.last(), Some(&Action::OtherApplication));
    h.send(Msg::Menu(MenuInput::Open(vec![at])));
    h.settle();
    let key = format!("context-menu-item-{at}-{app}");
    assert_eq!(h.text(key.as_str()).as_deref(), Some("Rtf Copier"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::Menu(MenuInput::Pick(vec![at, app])));
    h.settle();
    assert!(h.app().menu.is_none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !copy.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(copy.exists(), "the application ran on the file");

    let folder = h.app().tab().entries().position(|e| e.name() == "folder").unwrap();
    h.send(Msg::OpenMenu(300.0, 100.0, Some(folder)));
    let menu = h.app().menu.as_ref().unwrap();
    assert!(
        menu.actions.contains(&Action::OpenWith),
        "a folder keeps the dialog entry"
    );
    fs::remove_file(apps.join(&id)).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shift_f10_opens_the_menu_of_the_selected_item_under_it_with_the_first_entry_focused() {
    use zelazo::app::{Key, Modifiers};
    let dir = scratch("key-menu");
    fs::write(dir.join("b.txt"), b"b").unwrap();
    let mut h = harness_with(&dir, |_| {});
    h.settle();
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "b.txt"))
        .unwrap();
    let row_key = format!("t0-row-{row}");
    h.click(row_key.as_str()).unwrap();
    h.press_key(Key::F(10), Modifiers::SHIFT).unwrap();
    h.settle();
    let menu = h.rect("context-menu").unwrap();
    let item = h.rect(row_key.as_str()).unwrap();
    // The item menu is taller than the room under the row, so the window keeps it in by moving it up.
    assert!(
        menu.y <= item.y + item.height + 1.0,
        "menu {menu:?} from the row {item:?} up"
    );
    assert!(
        (menu.x - item.x - 32.0).abs() < 3.0,
        "menu {menu:?} at the start of the row {item:?}"
    );
    let tree = h.tree().unwrap();
    let focused: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.focused)
        .map(|n| n.key.to_string())
        .collect();
    assert_eq!(focused, ["context-menu-item-0"]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.key(Key::Escape).unwrap();
    h.settle();
    assert!(h.app().menu.is_none());

    h.click("t0-files-pane").unwrap();
    assert!(h.app().tab().selected.is_empty());
    h.press_key(Key::F(10), Modifiers::SHIFT).unwrap();
    h.settle();
    let menu = h.rect("context-menu").unwrap();
    let pane = h.rect(crate::view::files_key(0).as_str()).unwrap();
    assert!(
        menu.y >= pane.y && menu.y < pane.y + 40.0,
        "background menu {menu:?} at the top of {pane:?}"
    );
    let text = format!("{:?}", h.tree().unwrap());
    assert!(text.contains("New folder"), "the background menu");
    h.key(Key::Escape).unwrap();
    h.settle();
    h.click(row_key.as_str()).unwrap();
    h.key(Key::ContextMenu).unwrap();
    h.settle();
    assert!(
        h.app().menu.as_ref().is_some_and(|m| m.key.is_some()),
        "the Menu key opens the keyboard menu too"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_help_menu_shows_the_shortcuts_and_the_about_dialog() {
    let dir = crate::tests::fixture("help-menu");
    let mut h = crate::tests::harness(&dir);
    h.click("menubar-5").unwrap();
    h.settle();
    assert_eq!(
        h.text("menubar-5-menu-item-0-label").as_deref(),
        Some("Keyboard shortcuts")
    );
    h.click("menubar-5-menu-item-1").unwrap();
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::About));
    let version = h.text("about-version").unwrap();
    assert!(version.ends_with(env!("CARGO_PKG_VERSION")), "{version}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(zelazo::app::Key::Escape, zelazo::app::Modifiers::NONE)
        .unwrap();
    h.settle();
    assert_eq!(h.app().dialog, None);

    h.press_key(zelazo::app::Key::F(1), zelazo::app::Modifiers::NONE)
        .unwrap();
    h.settle();
    assert!(h.app().settings_open);
    assert_eq!(h.app().settings_page, crate::settings_ui::SettingsPage::Shortcuts);
    h.send(Msg::CloseSettings);
    h.settle();
    h.press_key(zelazo::app::Key::Char('?'), zelazo::app::Modifiers::CTRL)
        .unwrap();
    h.settle();
    assert!(h.app().settings_open, "Ctrl+? as in Nautilus");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn rare_ways_to_copy_and_marks_are_in_submenus_which_hold_only_what_applies() {
    use crate::menu::Group;
    let dir = crate::tests::fixture("menu-groups");
    let mut h = crate::tests::harness(&dir);
    let row = h.app().tab().entries().position(|e| e.name() == "a.txt").unwrap();
    h.send(Msg::OpenMenu(300.0, 100.0, Some(row)));
    h.settle();
    let menu = h.app().menu.clone().unwrap();
    assert!(menu.actions.contains(&Action::Rename) && !menu.actions.contains(&Action::Duplicate));
    assert_eq!(menu.marking, [Action::Star, Action::Pin, Action::AddBookmark]);
    let path = menu.path_to(Action::Duplicate).unwrap();
    let [group, inside] = path.as_slice() else {
        panic!("{path:?} is not in a submenu");
    };
    h.click(format!("context-menu-item-{group}").as_str()).unwrap();
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click(format!("context-menu-item-{group}-{inside}").as_str()).unwrap();
    crate::tests::wait_for(&mut h, "the duplicate", |app| app.tab().entries().count() == 3);

    h.send(Msg::SelectAll);
    h.send(Msg::OpenMenu(300.0, 100.0, Some(row)));
    assert!(
        !h.app().menu.as_ref().unwrap().actions.contains(&Action::Rename),
        "several items are renamed in bulk"
    );
    h.send(Msg::Star(true));
    h.send(Msg::ShowStarred);
    crate::tests::wait_for(&mut h, "the starred files", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    h.send(Msg::OpenMenu(300.0, 100.0, Some(0)));
    let menu = h.app().menu.as_ref().unwrap();
    assert!(!menu.copying.contains(&Action::Duplicate), "a collection is no folder");
    assert!(
        menu.actions.contains(&Action::Star) && !menu.actions.contains(&Action::Group(Group::Marking)),
        "a single mark needs no submenu"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn keys_pressed_over_a_menu_opened_with_the_mouse_never_reach_the_files() {
    let dir = scratch("menu-keys");
    for name in ["a.txt", "b.txt"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = crate::tests::harness(&dir);
    crate::tests::wait_for(&mut h, "listing", |app| app.tab().entries().count() == 2);
    h.click("t0-row-0").unwrap();
    for title in ["menubar-0", "context"] {
        if title == "context" {
            h.context_click("t0-row-0").unwrap();
        } else {
            h.click(title).unwrap();
        }
        h.key(Key::Delete).unwrap();
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        h.settle();
        assert_eq!(h.app().tab().selected.len(), 1, "{title}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "{title}");
        h.key(Key::Escape).unwrap();
        h.settle();
        assert_eq!(h.app().menu_bar_state.open, None, "{title}");
        assert!(h.app().menu.is_none(), "{title}");
        assert_eq!(h.app().tab().selected.len(), 1, "{title}: Escape closes the menu only");
    }

    h.click("menubar-0").unwrap();
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().menu_bar_state.open, Some(1));
    h.key(Key::Down).unwrap();
    h.settle();
    let tree = h.tree().unwrap();
    let focused = tree.nodes.iter().find(|n| n.focused).map(|n| n.key.to_string());
    assert!(focused.unwrap().starts_with("menubar-1-menu-item-"));
    h.context_click("t0-row-1").unwrap();
    h.settle();
    h.key(Key::Down).unwrap();
    h.settle();
    let tree = h.tree().unwrap();
    let focused = tree.nodes.iter().find(|n| n.focused).map(|n| n.key.to_string());
    assert_eq!(focused.as_deref(), Some("context-menu-item-0"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_view_menu_ticks_what_is_on() {
    let dir = fixture("view-ticks");
    let mut h = harness(&dir);
    let ticked = |h: &mut Harness<FileManager>| -> Vec<String> {
        h.click("menubar-2").unwrap();
        h.settle();
        let nodes = h.tree().unwrap().nodes;
        let on = nodes
            .iter()
            .filter(|n| n.key.as_str().starts_with("menubar-2-") && n.state.checked == Some(CheckState::On));
        let labels = on.map(|n| n.name.clone().unwrap_or_default()).collect();
        h.press_key(Key::Escape, Modifiers::NONE).unwrap();
        h.settle();
        labels
    };
    assert_eq!(ticked(&mut h), ["List", "Show sidebar"]);
    h.send(Msg::ShowHidden(true));
    h.send(Msg::ToggleView);
    h.settle();
    assert_eq!(ticked(&mut h), ["Show hidden files", "Icons", "Show sidebar"]);
    h.send(Msg::ShowHidden(false));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn paste_in_the_open_menu_bar_follows_what_the_clipboard_turns_out_to_hold() {
    let dir = fixture("menubar-paste");
    let mut h = harness(&dir);
    let paste = crate::menu_bar_ui::EDIT
        .iter()
        .position(|command| *command == crate::command::Command::Paste)
        .unwrap();
    let paste = format!("menubar-1-menu-item-{paste}");
    let disabled = |h: &mut Harness<FileManager>| {
        let tree = h.tree().unwrap();
        let item = tree.nodes.iter().find(|n| n.key.as_str() == paste);
        item.unwrap().state.disabled
    };
    h.click("menubar-1").unwrap();
    h.settle();
    assert!(disabled(&mut h));
    h.send(Msg::ClipboardProbed(crate::paste_text::ClipboardKind::Files, true));
    h.settle();
    assert!(!disabled(&mut h), "files copied in another program can be pasted");
    fs::remove_dir_all(&dir).unwrap();
}
