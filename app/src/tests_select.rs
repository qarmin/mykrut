use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::tests::harness;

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
    assert!(h.app().status().contains("3 matching items"), "{}", h.app().status());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_pattern_keeps_the_dialog_away_and_says_why() {
    let dir = folder("select-empty");
    let mut h = harness(&dir);
    h.send(crate::model::Msg::StartSelectPattern);
    h.settle();
    h.click("dialog-ok").unwrap();
    h.settle();
    assert!(h.app().tab().selected.is_empty());
    assert!(h.app().error.is_some());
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
    let at = actions
        .iter()
        .position(|a| *a == crate::menu::Action::NewFromTemplate(0))
        .unwrap();
    assert_eq!(actions.get(at - 1), Some(&crate::menu::Action::NewFile));
    assert!(!actions.contains(&crate::menu::Action::NewFromTemplate(1)));
    h.send(crate::model::Msg::MenuPick(at));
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
