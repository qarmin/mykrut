use std::fs;

use zelazo::{
    app::{Key, Modifiers},
    widgets::MenuInput,
};

use crate::{
    folder_color::FolderColor,
    icons::IconStyle,
    menu::{Action, Group},
    model::Msg,
    side_menu::SideEntry,
    tests::{fixture, harness, wait_for},
};

type H = zelazo::test::Harness<crate::model::FileManager>;

fn row_of(h: &H, name: &str) -> usize {
    h.app().tab().entries().position(|e| e.name() == name).unwrap()
}

fn group_at(h: &H) -> Option<usize> {
    let menu = h.app().menu.as_ref().unwrap();
    menu.actions
        .iter()
        .position(|a| *a == Action::Group(Group::FolderColor))
}

/// Picks `color` in the submenu of the open menu; the submenu starts with the default look.
fn pick(h: &mut H, color: Option<FolderColor>) {
    let group = group_at(h).unwrap();
    h.send(Msg::Menu(MenuInput::Open(vec![group])));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let at = color.map_or(0, |color| {
        1 + FolderColor::ALL.iter().position(|c| *c == color).unwrap()
    });
    h.send(Msg::Menu(MenuInput::Pick(vec![group, at])));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

fn drawn_blue(h: &mut H, key: &str) -> bool {
    h.node_json(key).unwrap().to_string().contains("c-folder-blue")
}

fn color_file() -> String {
    fs::read_to_string(crate::bookmarks::config_dir().unwrap().join("folder_colors.toml")).unwrap()
}

#[test]
fn a_color_picked_in_the_menu_paints_the_folder_and_its_tab_and_follows_a_rename_and_its_undo() {
    let dir = fixture("folder-color");
    let mut h = harness(&dir);
    let icon = format!("t0-row-{}-icon", row_of(&h, "sub"));
    assert!(!drawn_blue(&mut h, &icon));
    h.context_click(format!("t0-row-{}", row_of(&h, "sub")).as_str())
        .unwrap();
    h.settle();
    pick(&mut h, Some(FolderColor::Blue));
    assert_eq!(h.app().folder_colors.get(&dir.join("sub")), Some(FolderColor::Blue));
    assert!(color_file().contains("blue"));
    assert!(drawn_blue(&mut h, &icon));

    h.press_key(Key::F(2), Modifiers::NONE).unwrap();
    h.settle();
    h.send(Msg::DialogInput("renamed".to_owned()));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    wait_for(&mut h, "renamed", |app| {
        app.tab().entries().any(|e| e.name() == "renamed")
    });
    assert_eq!(h.app().folder_colors.get(&dir.join("renamed")), Some(FolderColor::Blue));
    assert!(color_file().contains("renamed"));
    h.send(Msg::Undo);
    wait_for(&mut h, "undone", |app| app.tab().entries().any(|e| e.name() == "sub"));
    assert_eq!(h.app().folder_colors.get(&dir.join("sub")), Some(FolderColor::Blue));

    h.send(Msg::Go(dir.join("sub")));
    wait_for(&mut h, "sub listed", |app| !app.tab().loading);
    h.send(Msg::NewTab);
    h.settle();
    assert!(drawn_blue(&mut h, "tab-0-icon"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_folders_are_offered_a_color_and_several_get_it_at_once() {
    let dir = fixture("folder-color-many");
    fs::create_dir(dir.join("other")).unwrap();
    let mut h = harness(&dir);
    let (sub, other, file) = (row_of(&h, "sub"), row_of(&h, "other"), row_of(&h, "a.txt"));
    h.context_click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    assert_eq!(group_at(&h), None);
    h.send(Msg::Menu(MenuInput::Close));

    h.click(format!("t0-row-{sub}").as_str()).unwrap();
    h.click_with(format!("t0-row-{other}").as_str(), Modifiers::CTRL)
        .unwrap();
    h.context_click(format!("t0-row-{other}").as_str()).unwrap();
    h.settle();
    pick(&mut h, Some(FolderColor::Red));
    for name in ["sub", "other"] {
        assert_eq!(h.app().folder_colors.get(&dir.join(name)), Some(FolderColor::Red));
    }
    h.context_click(format!("t0-row-{other}").as_str()).unwrap();
    h.settle();
    assert_eq!(h.app().menu_color(), Some(Some(FolderColor::Red)));
    pick(&mut h, None);
    assert_eq!(h.app().folder_colors.get(&dir.join("sub")), None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_bookmark_is_painted_from_its_own_menu_whatever_the_icon_style() {
    let dir = fixture("folder-color-side");
    let mut h = harness(&dir);
    h.send(Msg::AddBookmark);
    h.settle();
    let entry = SideEntry::Bookmark(dir.clone());
    h.send(Msg::SideMenu(20.0, 300.0, entry));
    h.settle();
    pick(&mut h, Some(FolderColor::Blue));
    assert!(drawn_blue(&mut h, "place-1000-icon"));
    h.send(Msg::SetIconStyle(IconStyle::Mono));
    h.settle();
    assert!(drawn_blue(&mut h, "place-1000-icon"));
    fs::remove_dir_all(&dir).unwrap();
}
