use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    openwith::SEARCH_KEY,
    tests::{fixture, harness, wait_for},
};

fn chosen_name(h: &zelazo::test::Harness<crate::model::FileManager>) -> Option<String> {
    let state = h.app().open_with.as_ref()?;
    state.chosen.and_then(|c| state.apps.get(c)).map(|a| a.name.clone())
}

/// Tests see the sample applications of `app/tests/apps`: Text Editor (recommended for text), Image Viewer, Media
/// Player, Web Browser.
#[test]
fn the_search_field_narrows_the_applications_and_the_arrows_pick_among_them() {
    let dir = fixture("openwith-search");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Text Editor"));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Image Viewer"),
        "the search field has the focus at once"
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.type_text(SEARCH_KEY, "A").unwrap();
    h.settle();
    let shown: Vec<String> = {
        let state = h.app().open_with.as_ref().unwrap();
        state.shown().iter().map(|i| state.apps[*i].name.clone()).collect()
    };
    assert_eq!(shown, ["Image Viewer", "Media Player"]);
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Image Viewer"),
        "the hidden choice moves to the first match"
    );
    assert_eq!(h.text("ow-row-1-label").unwrap(), "Media Player");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Media Player"));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(
        chosen_name(&h).as_deref(),
        Some("Media Player"),
        "the last stays chosen"
    );
    h.press_key(Key::Up, Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(chosen_name(&h).as_deref(), Some("Image Viewer"));
    h.send(Msg::OpenWithQuery("zzz".to_owned()));
    h.settle();
    assert_eq!(h.text("ow-no-match").unwrap(), "No application matches the search");
    assert!(chosen_name(&h).is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/open_with_icons.png with icons of the machine's theme (htop, vim) for a visual check"]
fn open_with_icons_screenshot() {
    let dir = fixture("openwith-icons");
    let mut h = harness(&dir);
    let _applications = crate::tests::applications_lock();
    let apps = dirs::data_local_dir().unwrap().join("applications");
    fs::create_dir_all(&apps).unwrap();
    for (id, name, icon) in [("shot-htop", "Htop", "htop"), ("shot-vim", "GVim", "gvim")] {
        fs::write(
            apps.join(format!("{id}.desktop")),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true %f\nIcon={icon}\n"),
        )
        .unwrap();
    }
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    crate::tests::wait_for(&mut h, "icons", |app| {
        app.open_with
            .as_ref()
            .is_some_and(|s| s.apps.iter().any(|a| a.icon.is_some()))
    });
    h.wait_until(std::time::Duration::from_secs(2), |_| false);
    h.save_png(std::path::Path::new("../tmp/open_with_icons.png")).unwrap();
    for id in ["shot-htop", "shot-vim"] {
        fs::remove_file(apps.join(format!("{id}.desktop"))).unwrap();
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// Several files with a program that takes one, in quotes and with the code inside a word.
#[test]
fn a_typed_command_keeps_its_quotes_and_runs_once_for_each_file() {
    let dir = fixture("openwith-typed");
    let log = dir.join("log");
    fs::write(&log, "").unwrap();
    let tool = dir.join("my tool.sh");
    fs::write(&tool, format!("#!/bin/sh\necho \"$#|$1|$2\" >> '{}'\n", log.display())).unwrap();
    fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(dir.join("b c.txt"), "x").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SelectAll);
    h.send(Msg::ShowOpenWith);
    h.settle();
    let count = h.app().open_with.as_ref().unwrap().paths.len();
    h.send(Msg::OpenWithCommand(format!("\"{}\" --in=%f 100%%", tool.display())));
    h.send(Msg::OpenWithRun);
    h.settle();
    assert!(h.app().error.is_none(), "{:?}", h.app().error);
    let lines = || {
        fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    wait_for(&mut h, "every file", |_| lines().len() == count);
    assert!(count >= 2);
    let wanted = format!("2|--in={}|100%", dir.join("b c.txt").display());
    assert!(lines().contains(&wanted), "{:?}", lines());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_text_editor_is_offered_for_a_script_and_for_a_file_without_an_extension() {
    let dir = fixture("openwith-kinds");
    fs::write(dir.join("tool.py"), "print()\n").unwrap();
    fs::write(dir.join("notes"), "words\n").unwrap();
    fs::write(dir.join("junk"), [0, 1, 2, 255]).unwrap();
    for (name, recommended) in [("tool.py", true), ("notes", true), ("junk", false)] {
        let mime = crate::default_app::mime_for(&dir.join(name));
        let apps = crate::default_app::apps_for_mime(mime.as_deref());
        let editor = apps.iter().find(|app| app.name == "Text Editor").unwrap();
        assert_eq!(editor.recommended, recommended, "{name}: {mime:?}");
    }
    assert_ne!(
        crate::default_app::mime_for(&dir.join("tool.py")).as_deref(),
        Some("text/plain"),
        "a default for scripts is not one for every text"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_is_opened_with_an_application_and_a_command_that_failed_stays_to_be_corrected() {
    let dir = fixture("openwith-folder");
    let mut h = harness(&dir);
    crate::tests_ops::select_by_name(&mut h, "sub");
    h.send(Msg::ShowOpenWith);
    h.settle();
    let state = h.app().open_with.as_ref().unwrap();
    assert_eq!(state.paths, [dir.join("sub")]);
    assert_eq!(state.mime.as_deref(), Some("inode/directory"));
    h.send(Msg::OpenWithCommand("/no/such/program --new".to_owned()));
    h.send(Msg::OpenWithRun);
    h.settle();
    assert_eq!(h.app().open_with.as_ref().unwrap().command, "/no/such/program --new");
    assert!(h.text("ow-problem").unwrap().contains("/no/such/program"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::OpenWithCommand("true".to_owned()));
    h.settle();
    h.rect("ow-problem").unwrap_err();
    h.send(Msg::OpenWithRun);
    assert!(h.app().open_with.is_none());
    fs::remove_dir_all(&dir).unwrap();
}
