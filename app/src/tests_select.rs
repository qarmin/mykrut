use std::fs;

use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
    widgets::MenuInput,
};

use crate::{
    model::FileManager,
    tests::{fixture, harness, wait_for},
};

fn folder(name: &str) -> std::path::PathBuf {
    let dir = mykrut_test_dir(name);
    for file in ["a.jpg", "b.JPG", "c.png", "notes.txt"] {
        fs::write(dir.join(file), b"x").unwrap();
    }
    fs::create_dir(dir.join("pics.jpg.d")).unwrap();
    dir
}

fn mykrut_test_dir(name: &str) -> std::path::PathBuf {
    let dir = crate::tests::test_root().join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn selected_names(h: &zelazo::test::Harness<crate::model::FileManager>) -> Vec<String> {
    let mut names: Vec<String> = h
        .app()
        .tab()
        .selected_entries()
        .iter()
        .map(|e| e.name().to_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn ctrl_s_selects_the_items_matching_a_pattern() {
    let dir = folder("select-pattern");
    let mut h = harness(&dir);
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    h.settle();
    h.type_text("dialog-name", "*.jpg; *.png").unwrap();
    h.click("dialog-ok").unwrap();
    h.settle();
    assert_eq!(selected_names(&h), ["a.jpg", "b.JPG", "c.png"]);
    assert!(h.app().dialog.is_none());
    assert!(h.app().status().contains("3 files selected"), "{}", h.app().status());
    assert_eq!(h.app().status_note, None, "the selection says it, and would outlive it");
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    h.settle();
    h.type_text("dialog-name", "*.nothing").unwrap();
    h.click("dialog-ok").unwrap();
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("No item matches"));
    assert_eq!(selected_names(&h).len(), 3, "nothing found leaves the selection");
    h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    h.settle();
    h.type_text("dialog-name", " ; ").unwrap();
    h.send(crate::model::Msg::DialogOk);
    h.settle();
    assert!(h.app().dialog.is_some() && !h.is_enabled("dialog-ok").unwrap());
    h.type_text("dialog-name", "*.txt").unwrap();
    h.click("dialog-ok").unwrap();
    h.settle();
    assert_eq!(
        selected_names(&h),
        ["notes.txt"],
        "what was selected before is not kept"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_pattern_selects_nothing_and_leaves_the_dialog() {
    let dir = folder("select-empty");
    let mut h = harness(&dir);
    h.send(crate::model::Msg::StartSelectPattern);
    h.settle();
    assert!(!h.is_enabled("dialog-ok").unwrap());
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().tab().selected.is_empty());
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::SelectPattern));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invert_selection_flips_every_shown_item_and_the_menu_offers_it() {
    let dir = folder("select-invert");
    let mut h = harness(&dir);
    h.send(crate::model::Msg::StartSelectPattern);
    h.settle();
    h.type_text("dialog-name", "*.jpg").unwrap();
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    h.press_key(
        Key::Char('i'),
        Modifiers {
            shift: true,
            ..Modifiers::CTRL
        },
    )
    .unwrap();
    h.settle();
    assert_eq!(selected_names(&h), ["c.png", "notes.txt", "pics.jpg.d"]);
    h.send(crate::model::Msg::OpenMenu(300.0, 500.0, None));
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    assert!(actions.contains(&crate::menu::Action::InvertSelection), "{actions:?}");
    assert!(actions.contains(&crate::menu::Action::SelectMatching), "{actions:?}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tab_in_the_location_field_completes_a_folder_name() {
    let dir = mykrut_test_dir("complete-path");
    for sub in ["subway", "submarine", "other"] {
        fs::create_dir(dir.join(sub)).unwrap();
    }
    let mut h = harness(&dir);
    h.press_key(Key::Char('l'), Modifiers::CTRL).unwrap();
    h.settle();
    let typed = format!("{}/subw", dir.display());
    h.send(crate::model::Msg::PathEdited(typed));
    h.settle();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().path_text, format!("{}/subway/", dir.display()));
    h.send(crate::model::Msg::PathEdited(format!("{}/su", dir.display())));
    h.settle();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().path_text, format!("{}/sub", dir.display()));
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().status().contains("submarine, subway"), "{}", h.app().status());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_empty_space_menu_makes_a_document_from_a_template() {
    let dir = mykrut_test_dir("template-doc");
    let templates = mykrut_test_dir("template-src");
    fs::write(templates.join("Report.md"), b"# Report\n").unwrap();
    fs::write(templates.join(".hidden"), b"").unwrap();
    let mut h = crate::tests::harness_with(&dir, |app| app.templates_dir = Some(templates.clone()));
    h.send(crate::model::Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    let group = crate::menu::Action::Group(crate::menu::Group::NewDocument);
    let at = actions.iter().position(|a| *a == group).unwrap();
    assert_eq!(actions.get(at - 1), Some(&crate::menu::Action::NewFile));
    h.send(crate::model::Msg::Menu(MenuInput::Open(vec![at])));
    h.settle();
    assert_eq!(
        h.text(format!("context-menu-item-{at}-0").as_str()).as_deref(),
        Some("Report")
    );
    h.rect(format!("context-menu-item-{at}-1").as_str()).unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(crate::model::Msg::Menu(MenuInput::Pick(vec![at, 0])));
    h.settle();
    assert_eq!(h.app().dialog_text, "Report.md");
    h.click("dialog-ok").unwrap();
    crate::tests::wait_for(&mut h, "the document", |app| {
        app.tab().entries().any(|e| e.name() == "Report.md")
    });
    assert_eq!(fs::read(dir.join("Report.md")).unwrap(), b"# Report\n");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&templates);
}

#[test]
fn recent_shows_the_recently_used_files_newest_first_and_closes_back_to_the_folder() {
    let dir = mykrut_test_dir("recent-view");
    for name in ["older.txt", "newer.txt", "kept.txt"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    let list = mykrut_core::recent::list_path().unwrap();
    fs::create_dir_all(list.parent().unwrap()).unwrap();
    let mark = |name: &str, at: &str| {
        format!(
            r#"<bookmark href="file://{}" visited="{at}"/>"#,
            dir.join(name).display()
        )
    };
    fs::write(
        &list,
        format!(
            "<xbel version=\"1.0\">{}{}</xbel>",
            mark("older.txt", "2025-01-01T00:00:00Z"),
            mark("newer.txt", "2026-01-01T00:00:00Z")
        ),
    )
    .unwrap();
    h.click("place-1497").unwrap();
    crate::tests::wait_for(&mut h, "recent files", |app| {
        app.tab().search.as_ref().is_some_and(|s| !s.searching)
    });
    let names: Vec<String> = h.app().tab().entries().map(|e| e.path.display().to_string()).collect();
    assert_eq!(
        names,
        [
            dir.join("newer.txt").display().to_string(),
            dir.join("older.txt").display().to_string()
        ]
    );
    h.rect("t0-collection-title").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.context_click("t0-row-0").unwrap();
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    let forget = actions
        .iter()
        .position(|a| *a == crate::menu::Action::ForgetRecent)
        .unwrap();
    h.send(crate::model::Msg::MenuPick(forget));
    crate::tests::wait_for(&mut h, "newer.txt forgotten", |app| app.tab().len() == 1);
    let left = mykrut_core::recent::read(&list, 10).unwrap();
    assert_eq!(left.len(), 1);
    assert!(dir.join("newer.txt").exists(), "the file itself stays");

    h.click("t0-recent-clear").unwrap();
    h.settle();
    assert_eq!(
        h.app().tab().len(),
        1,
        "the list of the whole desktop is not emptied without a question"
    );
    h.click("dialog-ok").unwrap();
    crate::tests::wait_for(&mut h, "list cleared", |app| app.tab().len() == 0);
    assert!(mykrut_core::recent::read(&list, 10).unwrap().is_empty());
    h.click("t0-search-close").unwrap();
    h.settle();
    assert!(h.app().tab().search.is_none());
    assert_eq!(h.app().tab().len(), 3);
    assert_eq!(h.app().tab().sort, crate::listing::Sort::default());
    let _ = fs::remove_file(&list);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_script_from_the_item_menu_runs_on_the_selection() {
    use std::os::unix::fs::PermissionsExt;

    let dir = folder("script-run");
    let scripts = mykrut_test_dir("script-src");
    let out = scripts.join("out.txt");
    let script = scripts.join("Show names.sh");
    fs::write(&script, format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(scripts.join("readme.txt"), b"not executable").unwrap();
    let mut h = crate::tests::harness_with(&dir, |app| app.scripts_dir = Some(scripts.clone()));
    let row = h.app().tab().entries().position(|e| e.name() == "notes.txt").unwrap();
    h.send(crate::model::Msg::OpenMenu(300.0, 200.0, Some(row)));
    h.settle();
    let actions = h.app().menu.as_ref().unwrap().actions.clone();
    let group = crate::menu::Action::Group(crate::menu::Group::Scripts);
    let at = actions.iter().position(|a| *a == group).unwrap();
    assert_eq!(actions.get(at + 1), Some(&crate::menu::Action::Properties));
    let menu = h.app().menu.as_ref().unwrap();
    assert_eq!(
        crate::menu::Group::Scripts.children(menu),
        [
            crate::menu::Action::RunScript(0),
            crate::menu::Action::OpenScriptsFolder
        ]
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(crate::model::Msg::Menu(MenuInput::Pick(vec![at, 0])));
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Started Show names"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut written = String::new();
    while !written.ends_with('\n') && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        written = fs::read_to_string(&out).unwrap_or_default();
    }
    assert_eq!(written.trim(), dir.join("notes.txt").display().to_string());
    h.send(crate::model::Msg::OpenMenu(300.0, 400.0, None));
    h.settle();
    let background = h.app().menu.as_ref().unwrap().actions.clone();
    assert!(
        !background.contains(&crate::menu::Action::Group(crate::menu::Group::Scripts)),
        "scripts act on items only"
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&scripts);
}

#[test]
fn a_script_in_a_subfolder_runs_from_a_deeper_submenu_and_the_folder_opens_from_the_menu() {
    use std::os::unix::fs::PermissionsExt;

    let dir = folder("script-sub");
    let scripts = mykrut_test_dir("script-sub-src");
    let out = scripts.join("out.txt");
    fs::create_dir_all(scripts.join("Images")).unwrap();
    let script = scripts.join("Images/Tag.sh");
    fs::write(&script, format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let mut h = crate::tests::harness_with(&dir, |app| app.scripts_dir = Some(scripts.clone()));
    let row = h.app().tab().entries().position(|e| e.name() == "a.jpg").unwrap();
    h.send(crate::model::Msg::OpenMenu(300.0, 200.0, Some(row)));
    h.settle();
    let group = crate::menu::Action::Group(crate::menu::Group::Scripts);
    let at = h
        .app()
        .menu
        .as_ref()
        .unwrap()
        .actions
        .iter()
        .position(|a| *a == group)
        .unwrap();
    h.send(crate::model::Msg::Menu(MenuInput::Open(vec![at])));
    h.send(crate::model::Msg::Menu(MenuInput::Open(vec![at, 0])));
    h.settle();
    assert_eq!(
        h.text(format!("context-menu-item-{at}-0").as_str()).as_deref(),
        Some("Images")
    );
    assert_eq!(
        h.text(format!("context-menu-item-{at}-0-0").as_str()).as_deref(),
        Some("Tag")
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(crate::model::Msg::Menu(MenuInput::Pick(vec![at, 0, 0])));
    h.settle();
    assert_eq!(h.app().status_note.as_deref(), Some("Started Tag"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !out.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(out.exists(), "the script ran");

    h.send(crate::model::Msg::OpenMenu(300.0, 200.0, Some(row)));
    h.send(crate::model::Msg::Menu(MenuInput::Pick(vec![at, 1])));
    crate::tests::wait_for(&mut h, "scripts folder", |app| {
        app.tab().current == scripts && !app.tab().loading
    });
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&scripts);
}

#[test]
fn a_name_typed_over_the_files_takes_spaces_and_is_corrected_with_backspace() {
    let dir = fixture("typed-name");
    for name in ["my holiday.txt", "my house.txt", "mine.txt"] {
        fs::write(dir.join(name), b"x").unwrap();
    }
    let mut h = harness(&dir);
    let press = |h: &mut Harness<FileManager>, keys: &[Key]| {
        for key in keys {
            h.press_key(*key, Modifiers::NONE).unwrap();
        }
        h.settle();
    };
    let selected = |h: &Harness<FileManager>| h.app().tab().selected_paths();
    press(&mut h, &[Key::Char('m'), Key::Char('y'), Key::Space, Key::Char('h')]);
    press(&mut h, &[Key::Char('o'), Key::Char('u')]);
    assert!(h.app().preview.is_none(), "a space is a part of the name");
    assert_eq!(selected(&h), [dir.join("my house.txt")]);
    press(&mut h, &[Key::Char('x')]);
    assert!(h.app().tab().type_ahead.as_ref().is_some_and(|t| !t.found));
    press(&mut h, &[Key::Backspace]);
    assert_eq!(h.app().tab().current, dir, "Backspace takes a letter back");
    assert!(
        h.app()
            .tab()
            .type_ahead
            .as_ref()
            .is_some_and(|t| t.found && t.buffer == "my hou")
    );
    press(&mut h, &[Key::Escape]);
    assert!(h.app().tab().type_ahead.is_none());
    assert_eq!(selected(&h), [dir.join("my house.txt")], "Escape ends only the typing");

    let visited: Vec<_> = (0..4)
        .map(|_| {
            press(&mut h, &[Key::Char('m')]);
            selected(&h).remove(0).file_name().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        visited,
        ["mine.txt", "my holiday.txt", "my house.txt", "mine.txt"],
        "one letter pressed again and again steps through its names"
    );
    press(&mut h, &[Key::Escape, Key::Backspace]);
    wait_for(&mut h, "the folder above", |app| app.tab().current != dir);
    fs::remove_dir_all(&dir).unwrap();
}
