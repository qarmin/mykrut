use std::{fs, path::Path};

use zelazo::{
    app::{Key, Modifiers},
    test::{Find, Harness},
    widgets::MenuInput,
};

use crate::{
    folder_color::FolderColor,
    folder_pick::{Blocked, PickMsg},
    menu::{Action, Group},
    model::{FileManager, Msg},
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
};

type H = Harness<FileManager>;

fn write_picture(path: &Path) {
    let image = imagia::Image::from_u8(8, 4, imagia::ColorType::Rgba, vec![200; 8 * 4 * 4]).unwrap();
    image.save(path).unwrap();
}

fn listed(h: &mut H) {
    wait_for(h, "listed", |app| app.folder_pick.as_ref().is_some_and(|p| !p.loading));
}

fn sampled(h: &mut H) {
    wait_for(h, "picture read", |app| app.folder_pictures.is_idle());
}

fn clean(h: &mut H) {
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

fn row_of(h: &H, name: &str) -> usize {
    h.app().tab().entries().position(|e| e.name() == name).unwrap()
}

/// Opens the menu of the folder `name` and picks `action` in its Folder icon submenu.
fn pick_in_menu(h: &mut H, name: &str, action: Action) {
    let row = row_of(h, name);
    h.context_click(format!("t0-row-{row}").as_str()).unwrap();
    h.settle();
    let menu = h.app().menu.as_ref().unwrap();
    let group = Action::Group(Group::FolderIcon);
    let top = menu.actions.iter().position(|a| *a == group).unwrap();
    let at = Group::FolderIcon
        .children(menu)
        .iter()
        .position(|a| *a == action)
        .unwrap();
    h.send(Msg::Menu(MenuInput::Pick(vec![top, at])));
    h.settle();
}

fn picture_file() -> String {
    fs::read_to_string(crate::bookmarks::config_dir().unwrap().join("folder_pictures.toml")).unwrap()
}

#[test]
fn a_picture_chosen_from_the_menu_is_the_icon_and_follows_a_rename_until_a_color_replaces_it() {
    let dir = fixture("folder-picture");
    let cover = dir.join("sub/cover.png");
    write_picture(&cover);
    fs::write(dir.join("sub/notes.txt"), "no picture").unwrap();
    let mut h = harness(&dir);
    pick_in_menu(&mut h, "sub", Action::FolderPicture);
    listed(&mut h);
    let pick = h.app().folder_pick.as_ref().unwrap();
    assert_eq!(pick.dir, dir.join("sub"), "the chooser starts inside the folder");
    assert_eq!(pick.pictures, ["cover.png"]);
    assert_eq!(pick.blocked(), Some(Blocked::NoPicture));
    h.click("pick-row-0").unwrap();
    sampled(&mut h);
    h.rect("pick-sample-thumb").unwrap();
    clean(&mut h);
    h.click("pick-ok").unwrap();
    h.settle();
    assert!(h.app().folder_pick.is_none());
    assert_eq!(h.app().pick_last_dir, None, "not a destination of copies");
    let row = row_of(&h, "sub");
    h.rect(format!("t0-row-{row}-icon-thumb").as_str()).unwrap();
    assert!(picture_file().contains("cover.png"));
    clean(&mut h);

    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.send(Msg::DialogInput("renamed".to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "renamed", |app| {
        app.tab().entries().any(|e| e.name() == "renamed")
    });
    sampled(&mut h);
    let renamed = dir.join("renamed");
    assert_eq!(
        h.app().folder_pictures.chosen_for(&renamed),
        Some(renamed.join("cover.png").as_path())
    );
    assert!(h.app().folder_pictures.get(&renamed).is_some());
    h.send(Msg::SetViewMode(ViewMode::Grid));
    h.settle();
    let row = row_of(&h, "renamed");
    h.rect(format!("t0-cell-{row}-thumb").as_str()).unwrap();
    clean(&mut h);
    h.send(Msg::SetViewMode(ViewMode::List));
    h.settle();

    pick_in_menu(&mut h, "renamed", Action::Paint(Some(FolderColor::Blue)));
    assert_eq!(h.app().folder_pictures.chosen_for(&renamed), None);
    assert_eq!(h.app().folder_colors.get(&renamed), Some(FolderColor::Blue));
    assert!(!picture_file().contains("cover.png"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_is_no_picture_is_refused_and_escape_keeps_the_usual_icon() {
    let dir = fixture("folder-picture-broken");
    fs::write(dir.join("sub/broken.png"), "not a picture").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::Pick(PickMsg::StartPicture(vec![dir.join("sub")])));
    listed(&mut h);
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    sampled(&mut h);
    assert!(
        !h.find_all(&Find::text("This picture cannot be read."))
            .unwrap()
            .is_empty()
    );
    clean(&mut h);
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().folder_pick.is_some(), "Enter does not take it");
    h.press_key(Key::Escape, Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().folder_pick.is_none());
    assert_eq!(h.app().folder_pictures.chosen_for(&dir.join("sub")), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_picture_in_properties_opens_the_chooser_and_a_double_click_takes_a_picture() {
    let dir = fixture("folder-picture-props");
    write_picture(&dir.join("sub/cover.png"));
    fs::create_dir(dir.join("sub/deeper")).unwrap();
    let mut h = harness(&dir);
    let row = row_of(&h, "sub");
    h.click(format!("t0-row-{row}").as_str()).unwrap();
    h.send(Msg::ShowProperties);
    h.settle();
    h.click(crate::props_header::PICTURE_BUTTON).unwrap();
    listed(&mut h);
    assert!(h.app().properties.is_none());
    assert_eq!(h.app().folder_pick.as_ref().unwrap().len(), 2);
    h.double_click("pick-row-1").unwrap();
    sampled(&mut h);
    assert!(h.app().folder_pick.is_none());
    assert!(h.app().folder_pictures.get(&dir.join("sub")).is_some());
    h.send(Msg::ShowProperties);
    h.settle();
    h.rect("props-header-thumb").unwrap();
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}
