use std::fs;

use crate::{
    model::Msg,
    tests::{fixture, harness, wait_for},
};

#[test]
fn the_mount_image_entry_appears_only_for_a_disk_image() {
    use crate::menu::Action;
    let dir = fixture("mount-image-menu");
    fs::write(dir.join("disk.iso"), b"x").unwrap();
    let mut h = harness(&dir);
    h.settle();
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        (0..h.app().tab().len())
            .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
            .unwrap()
    };
    for (name, expected) in [("disk.iso", true), ("a.txt", false)] {
        let row = row_of(&h, name);
        h.send(Msg::OpenMenu(120.0, 120.0, Some(row)));
        h.settle();
        let has = h.app().menu.as_ref().unwrap().actions.contains(&Action::MountImage);
        assert_eq!(has, expected, "{name}");
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::Menu(zelazo::widgets::MenuInput::Close));
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_a_locked_volume_asks_for_its_passphrase_and_a_wrong_one_asks_again() {
    use crate::{devices::Device, model::Dialog};
    let dir = fixture("locked");
    let mut h = harness(&dir);
    let open_in = h.app().this_tab();
    let locked = Device {
        device: "/dev/sdc1".into(),
        name: "Vault".into(),
        locked: true,
        ..Device::default()
    };
    h.send(Msg::DevicesListed(vec![locked.clone()]));
    h.send(Msg::OpenDevice(0));
    h.settle();
    let asks = |retry| Dialog::UnlockDevice {
        device: Box::new(locked.clone()),
        open_in: open_in.clone(),
        retry,
    };
    assert_eq!(h.app().dialog, Some(asks(false)));
    h.rect("dialog-ok").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    // OK closes the dialog, and the answer comes later
    h.send(Msg::DialogCancel);
    h.send(Msg::UnlockRefused {
        device: Box::new(locked.clone()),
        open_in: open_in.clone(),
    });
    h.settle();
    assert_eq!(h.app().dialog, Some(asks(true)));
    assert!(!h.is_enabled("dialog-ok").unwrap(), "nothing typed yet");
    assert_eq!(
        h.text(crate::password_dialog::ERROR_KEY).as_deref(),
        Some("Wrong password, try again.")
    );
    h.send(Msg::DialogInput("secret".into()));
    h.settle();
    assert!(h.is_enabled("dialog-ok").unwrap());
    assert_ne!(h.text("dialog-name-text").as_deref(), Some("secret"), "masked");
    h.click(crate::password_dialog::SHOW_KEY).unwrap();
    h.settle();
    assert_eq!(h.text("dialog-name-text").as_deref(), Some("secret"), "shown");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the error of a device without a block object", |app| {
        app.error.is_some()
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_tab_onto_another_reorders_the_strip_and_keeps_the_active_tab() {
    let dir = fixture("tab-reorder");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::NewTab);
    h.settle();
    h.rect("tab-0").unwrap();
    let ids: Vec<u64> = h.app().tabs.iter().map(|t| t.id).collect();
    h.send(Msg::SelectTab(0));
    h.settle();
    h.drag("tab-0", "tab-2").unwrap();
    h.settle();
    let after: Vec<u64> = h.app().tabs.iter().map(|t| t.id).collect();
    assert_eq!(after, [ids[1], ids[2], ids[0]]);
    assert_eq!(h.app().tab().id, ids[0], "the dragged tab is still the active one");
    assert_eq!(h.app().active, 2);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn moving_a_tab_keeps_the_split_panes_on_their_tabs() {
    let dir = fixture("tab-reorder-split");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::ToggleSplit);
    h.settle();
    let before: Vec<u64> = h.app().split.unwrap().iter().map(|&i| h.app().tabs[i].id).collect();
    h.send(Msg::MoveTab { from: 0, to: 1 });
    h.settle();
    let after: Vec<u64> = h.app().split.unwrap().iter().map(|&i| h.app().tabs[i].id).collect();
    assert_eq!(before, after);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_a_bookmark_of_a_deleted_folder_offers_to_remove_it() {
    use crate::model::Dialog;
    let dir = fixture("missing-bookmark");
    let gone = dir.join("gone");
    fs::create_dir_all(&gone).unwrap();
    let mut h = harness(&dir);
    h.settle();
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "gone"))
        .unwrap();
    h.send(Msg::RowDown {
        row,
        modifiers: zelazo::app::Modifiers::NONE,
        clicks: 1,
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.send(Msg::AddBookmark);
    h.settle();
    assert_eq!(h.app().bookmarks.entries.len(), 1);
    fs::remove_dir(&gone).unwrap();
    h.send(Msg::Go(gone.clone()));
    wait_for(&mut h, "the dialog", |app| app.dialog.is_some());
    assert_eq!(h.app().dialog, Some(Dialog::MissingBookmark(gone)));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("dialog-ok").unwrap();
    h.settle();
    assert!(h.app().bookmarks.entries.is_empty());
    h.send(Msg::Go(dir.join("nowhere")));
    h.settle();
    assert!(
        h.app().dialog.is_none(),
        "an unbookmarked missing folder only shows the error"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_d_bookmarks_the_current_folder() {
    let dir = fixture("ctrl-d");
    let mut h = harness(&dir);
    h.settle();
    h.press_key(zelazo::app::Key::Char('d'), zelazo::app::Modifiers::CTRL)
        .unwrap();
    h.settle();
    assert_eq!(h.app().bookmarks.entries.len(), 1);
    assert_eq!(h.app().bookmarks.entries[0].path, dir.display().to_string());
    fs::remove_dir_all(&dir).unwrap();
}

fn open_preview(h: &mut zelazo::test::Harness<crate::model::FileManager>, name: &str) {
    let row = h.app().tab().entries().position(|e| e.name() == name).unwrap();
    h.send(Msg::RowDown {
        row,
        modifiers: zelazo::app::Modifiers::NONE,
        clicks: 1,
        origin: (0.0, 0.0),
        on_item: false,
    });
    h.press_key(zelazo::app::Key::Space, zelazo::app::Modifiers::NONE)
        .unwrap();
    wait_for(h, "the preview body", |a| {
        a.preview.as_ref().is_some_and(|p| p.body.is_some())
    });
}

#[test]
fn space_previews_text_and_images_and_closes_again() {
    use crate::preview::Body;
    let dir = fixture("preview");
    fs::write(dir.join("a.txt"), "first line\nsecond line\n").unwrap();
    fs::write(dir.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
    let image = imagia::Image::from_u8(40, 20, imagia::ColorType::Rgba, vec![200; 40 * 20 * 4]).unwrap();
    fs::write(dir.join("p.png"), image.to_png().unwrap()).unwrap();
    let mut h = harness(&dir);
    open_preview(&mut h, "a.txt");
    h.settle();
    assert!(matches!(&h.app().preview.as_ref().unwrap().body, Some(Body::Text(t)) if t.starts_with("first line")));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(zelazo::app::Key::Escape, zelazo::app::Modifiers::NONE)
        .unwrap();
    h.settle();
    assert!(h.app().preview.is_none(), "escape");
    open_preview(&mut h, "blob.bin");
    h.settle();
    assert!(matches!(&h.app().preview.as_ref().unwrap().body, Some(Body::Facts(f)) if f.rows.len() == 3));
    assert_eq!(h.text("preview-fact-1-value").as_deref(), Some("4 bytes"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::ClosePreview);
    open_preview(&mut h, "p.png");
    h.settle();
    assert!(matches!(&h.app().preview.as_ref().unwrap().body, Some(Body::Image(r)) if r.width == 40));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(zelazo::app::Key::Escape, zelazo::app::Modifiers::NONE)
        .unwrap();
    h.settle();
    assert!(h.app().preview.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn space_previews_the_first_page_of_a_pdf() {
    use crate::preview::Body;
    let dir = fixture("preview-pdf");
    let pdf = "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
        2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
        3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R /Resources << >> >>\nendobj\n\
        4 0 obj\n<< /Length 27 >>\nstream\n1 0 0 rg 20 20 160 260 re f\nendstream\nendobj\n\
        trailer\n<< /Size 5 /Root 1 0 R >>\n%%EOF\n";
    fs::write(dir.join("doc.pdf"), pdf).unwrap();
    let mut h = harness(&dir);
    open_preview(&mut h, "doc.pdf");
    h.settle();
    assert!(matches!(&h.app().preview.as_ref().unwrap().body, Some(Body::Image(r)) if r.height > r.width));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn arrows_step_the_preview_over_folders_and_files() {
    let dir = fixture("preview-step");
    fs::write(dir.join("a.txt"), "alpha").unwrap();
    fs::remove_dir_all(dir.join("sub")).unwrap();
    fs::create_dir(dir.join("packed")).unwrap();
    fs::write(dir.join("packed/inside.txt"), "12345").unwrap();
    let packed = std::process::Command::new("tar")
        .args(["-cf", "b.tar", "packed"])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(packed.success());
    fs::write(dir.join("c.txt"), "gamma").unwrap();
    let mut h = harness(&dir);
    open_preview(&mut h, "a.txt");
    h.press_key(zelazo::app::Key::Right, zelazo::app::Modifiers::NONE)
        .unwrap();
    wait_for(&mut h, "what the archive holds", |a| {
        a.preview
            .as_ref()
            .is_some_and(|p| p.body.is_some() && p.path.ends_with("b.tar"))
    });
    h.settle();
    assert_eq!(h.text("preview-summary").as_deref(), Some("1 folder, 1 file (5 B)"));
    assert_eq!(h.text("preview-item-1-name").as_deref(), Some("inside.txt"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.press_key(zelazo::app::Key::Right, zelazo::app::Modifiers::NONE)
        .unwrap();
    wait_for(&mut h, "the last file", |a| {
        a.preview
            .as_ref()
            .is_some_and(|p| p.body.is_some() && p.path.ends_with("c.txt"))
    });
    h.press_key(zelazo::app::Key::Right, zelazo::app::Modifiers::NONE)
        .unwrap();
    assert!(
        h.app().preview.as_ref().unwrap().path.ends_with("c.txt"),
        "no file after the last"
    );
    h.press_key(zelazo::app::Key::Left, zelazo::app::Modifiers::NONE)
        .unwrap();
    wait_for(&mut h, "the archive again", |a| {
        a.preview
            .as_ref()
            .is_some_and(|p| p.body.is_some() && p.path.ends_with("b.tar"))
    });
    h.press_key(zelazo::app::Key::Space, zelazo::app::Modifiers::NONE)
        .unwrap();
    assert!(h.app().preview.is_none(), "Space closes the preview");
    open_preview(&mut h, "packed");
    h.settle();
    assert_eq!(h.text("preview-summary").as_deref(), Some("1 file (5 B)"));
    h.click("preview-open").unwrap();
    h.settle();
    assert!(h.app().preview.is_none());
    assert_eq!(h.app().tab().current, dir.join("packed"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/screenshot_preview.png"]
fn screenshot_preview() {
    let dir = fixture("preview-shot");
    let image = imagia::Image::from_u8(
        300,
        200,
        imagia::ColorType::Rgba,
        [30u8, 120, 200, 255].repeat(300 * 200),
    )
    .unwrap();
    fs::write(dir.join("p.png"), image.to_png().unwrap()).unwrap();
    let mut h = harness(&dir);
    open_preview(&mut h, "p.png");
    h.settle();
    h.save_png(std::path::Path::new("../tmp/screenshot_preview.png"))
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn set_as_wallpaper_is_offered_for_one_picture_and_hands_it_to_the_desktop() {
    use crate::menu::Action;
    let dir = fixture("wallpaper");
    crate::tests_grid::write_png(&dir.join("sunset.png"), 32, 24, [200, 120, 40]);
    fs::write(dir.join("a.txt"), "x").unwrap();
    let mut h = harness(&dir);
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        (0..h.app().tab().len())
            .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
            .unwrap()
    };
    for (name, expected) in [("sunset.png", true), ("a.txt", false)] {
        h.send(Msg::OpenMenu(120.0, 120.0, Some(row_of(&h, name))));
        h.settle();
        let has = h.app().menu.as_ref().unwrap().actions.contains(&Action::SetWallpaper);
        assert_eq!(has, expected, "{name}");
        h.send(Msg::Menu(zelazo::widgets::MenuInput::Close));
    }
    h.send(Msg::OpenMenu(120.0, 120.0, Some(row_of(&h, "sunset.png"))));
    h.settle();
    let at = h
        .app()
        .menu
        .as_ref()
        .unwrap()
        .actions
        .iter()
        .position(|a| *a == Action::SetWallpaper);
    h.click(format!("context-menu-item-{}", at.unwrap()).as_str()).unwrap();
    let picture = dir.join("sunset.png");
    wait_for(&mut h, "the picture handed to the desktop", |_| {
        crate::wallpaper::SET.lock().unwrap().contains(&picture)
    });
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn names_in_the_hidden_file_and_backups_hide_until_hidden_files_are_shown() {
    let dir = fixture("dot-hidden");
    fs::write(dir.join(".hidden"), "a.txt\n").unwrap();
    fs::write(dir.join("draft.md~"), "").unwrap();
    fs::write(dir.join("kept.md"), "").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::ShowHidden(false));
    wait_for(&mut h, "listing", |app| !app.tab().loading);
    let names = |h: &zelazo::test::Harness<crate::model::FileManager>| {
        h.app().tab().entries().map(|e| e.name().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(names(&h), ["sub", "kept.md"]);
    h.send(Msg::ShowHidden(true));
    h.settle();
    for name in ["a.txt", "draft.md~", ".hidden"] {
        assert!(names(&h).iter().any(|n| n == name), "{name} in {:?}", names(&h));
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unmounted_phone_is_drawn_with_the_phone_icon_and_without_unmount_or_eject() {
    use crate::devices::{DeviceIcon, DeviceKind};
    let dir = fixture("phone-volume");
    let mut h = harness(&dir);
    let phone = crate::phones::volume_device("Pixel 7", "mtp://Google_Pixel_7_1A2B3C/");
    assert_eq!(
        (phone.icon, phone.kind, phone.mount.as_deref()),
        (DeviceIcon::Phone, DeviceKind::Removable, None)
    );
    assert_eq!(crate::phones::volume_uri(&phone), Some("mtp://Google_Pixel_7_1A2B3C/"));
    h.send(Msg::DevicesListed(vec![phone]));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert_eq!(h.text("place-2000").as_deref(), Some("Pixel 7 (MTP)"));
    assert!(h.rect("unmount-0").is_err(), "nothing to unmount yet");
    assert!(h.rect("eject-0").is_err(), "gvfs ejects nothing here");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_an_unmounted_device_says_it_is_mounting_until_the_outcome() {
    let dir = fixture("mounting-note");
    let mut h = harness(&dir);
    let phone = crate::phones::volume_device("Pixel 7", "mtp://Google_Pixel_7_1A2B3C/");
    let disk = crate::devices::Device {
        name: "Spare".into(),
        ..crate::devices::Device::default()
    };
    h.send(Msg::DevicesListed(vec![disk, phone]));
    h.send(Msg::OpenDevice(0));
    assert!(h.app().status().contains("Mounting Spare..."), "{}", h.app().status());
    wait_for(&mut h, "the outcome", |app| app.error.is_some());
    assert_eq!(h.app().status_note, None, "no note left to come back after the error");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_button_that_does_what_a_dialog_asks_is_named_after_it_and_stands_last_at_the_end() {
    let dir = fixture("footer");
    let mut h = harness(&dir);
    h.send(Msg::StartNewFolder);
    h.settle();
    let (cancel, ok) = (h.rect("dialog-cancel").unwrap(), h.rect("dialog-ok").unwrap());
    let field = h.rect(crate::dialogs::NAME_FIELD).unwrap();
    assert!(cancel.x + cancel.width <= ok.x, "{cancel:?} {ok:?}");
    assert!(
        (ok.x + ok.width - field.x - field.width).abs() < 1.0,
        "{ok:?} {field:?}"
    );
    assert_eq!(h.text("dialog-ok-label").as_deref(), Some("Create"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn a_preview_that_ends_late_changes_nothing_and_a_held_arrow_reads_only_what_is_shown_last() {
    use crate::preview::Body;
    let dir = fixture("preview-held");
    for i in 0..30 {
        fs::write(dir.join(format!("n{i:02}.txt")), format!("text {i}")).unwrap();
    }
    let mut h = harness(&dir);
    open_preview(&mut h, "n00.txt");
    h.send(Msg::PreviewLoaded(0, Body::Text("of an earlier preview".into())));
    let body = |app: &crate::model::FileManager| match &app.preview.as_ref()?.body {
        Some(Body::Text(text)) => Some(text.clone()),
        _ => None,
    };
    assert_eq!(body(h.app()).as_deref(), Some("text 0"));
    for _ in 0..29 {
        h.send(Msg::StepPreview(false));
    }
    wait_for(&mut h, "the last file", |app| body(app).as_deref() == Some("text 29"));
    fs::remove_dir_all(&dir).unwrap();
}
