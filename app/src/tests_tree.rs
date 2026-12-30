use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::{FileManager, Msg},
    side_tree::SidebarMode,
    tests::{fixture, harness, harness_with, wait_for},
};

type H = zelazo::test::Harness<FileManager>;

fn labels(h: &H) -> Vec<(usize, String)> {
    h.app()
        .side_tree
        .rows()
        .iter()
        .map(|row| (row.depth, row.label.clone()))
        .collect()
}

pub(crate) fn tree_harness(dir: &std::path::Path) -> H {
    let root = dir.to_path_buf();
    let mut h = harness_with(dir, move |app| {
        app.side_tree.set_roots(vec![("Root".to_owned(), root)]);
        app.side_tree.mode = SidebarMode::Tree;
    });
    h.send(Msg::Refresh);
    wait_for(&mut h, "tree listed", |app| app.side_tree.pending() == 0);
    h
}

#[test]
fn the_tree_reveals_the_current_folder_and_a_click_on_a_folder_opens_it() {
    let dir = fixture("side-tree");
    fs::create_dir_all(dir.join("sub/inner/deep")).unwrap();
    fs::create_dir_all(dir.join(".secret")).unwrap();
    fs::create_dir_all(dir.join("other")).unwrap();
    let mut h = tree_harness(&dir);
    h.send(Msg::Go(dir.join("sub/inner")));
    wait_for(&mut h, "ancestors listed", |app| {
        app.side_tree.pending() == 0 && !app.tab().loading
    });
    h.settle();
    let expected = [(0, "Root"), (1, "other"), (1, "sub"), (2, "inner")];
    let expected: Vec<(usize, String)> = expected.iter().map(|&(d, l)| (d, l.to_owned())).collect();
    assert_eq!(
        labels(&h),
        expected,
        "hidden folders and files stay out, inner is not expanded"
    );
    assert_eq!(h.app().side_tree.selected_row(), Some(3));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.click("side-tree-row-1").unwrap();
    wait_for(&mut h, "other opened", |app| app.tab().current == dir.join("other"));
    assert_eq!(h.app().side_tree.selected_row(), Some(1));

    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    wait_for(&mut h, "sub opened by the keys", |app| {
        app.tab().current == dir.join("sub")
    });

    h.click("side-tree-row-2-mark").unwrap();
    h.settle();
    assert_eq!(labels(&h).len(), 3, "sub collapsed: {:?}", labels(&h));
    h.click("side-tree-row-2-mark").unwrap();
    wait_for(&mut h, "sub expanded again", |app| app.side_tree.rows().len() == 4);

    h.send(Msg::ShowHidden(true));
    h.settle();
    assert!(labels(&h).iter().any(|(_, l)| l == ".secret"), "{:?}", labels(&h));
    h.send(Msg::ShowHidden(false));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_sidebar_switches_between_places_and_the_tree() {
    let dir = fixture("side-tree-mode");
    let mut h = harness(&dir);
    assert_eq!(h.app().side_tree.mode, SidebarMode::Places);
    let command = crate::command::Command::FolderTree;
    assert_eq!(command.item(h.app()).label, "Show folder tree in sidebar");
    h.click("sidebar-modes-1").unwrap();
    h.settle();
    assert_eq!(h.app().side_tree.mode, SidebarMode::Tree);
    assert!(h.tree().unwrap().nodes.iter().any(|n| n.key.as_str() == "side-tree"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert!(crate::settings::load().sidebar_tree);
    h.send(command.msg(h.app()));
    h.settle();
    assert_eq!(h.app().side_tree.mode, SidebarMode::Places);
    assert!(h.tree().unwrap().nodes.iter().any(|n| n.key.as_str() == "place-0"));
    assert!(!crate::settings::load().sidebar_tree);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deep_folders_with_long_names_stay_inside_a_narrow_tree() {
    let dir = fixture("side-tree-deep");
    let deep = dir.join("a folder with a long name/b/c/d/e/f/g/h/i/j");
    fs::create_dir_all(&deep).unwrap();
    let mut h = tree_harness(&dir);
    h.send(Msg::SidebarResize(120.0));
    h.send(Msg::Go(deep));
    wait_for(&mut h, "deep revealed", |app| {
        app.side_tree.pending() == 0 && !app.tab().loading
    });
    h.settle();
    assert_eq!(h.app().side_tree.rows().len(), 12);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn letters_go_to_a_folder_of_the_tree_by_its_name() {
    let dir = fixture("side-tree-letters");
    for name in ["music", "pictures", "movies", "places"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    let mut h = tree_harness(&dir);
    wait_for(&mut h, "folders listed", |app| app.side_tree.rows().len() > 4);
    h.click("side-tree-row-0").unwrap();
    h.press_key(Key::Char('p'), Modifiers::NONE).unwrap();
    wait_for(&mut h, "pictures opened", |app| {
        app.tab().current == dir.join("pictures")
    });
    h.press_key(Key::Char('l'), Modifiers::NONE).unwrap();
    wait_for(&mut h, "places opened", |app| app.tab().current == dir.join("places"));
    assert!(h.app().tab().type_ahead.is_none(), "the files do not hear the letters");
    h.press_key(Key::Char('x'), Modifiers::NONE).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("places"));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn folders_made_or_removed_elsewhere_show_in_the_expanded_parts_of_the_tree() {
    let dir = fixture("side-tree-watch");
    fs::create_dir_all(dir.join("sub/inner")).unwrap();
    fs::create_dir(dir.join("other")).unwrap();
    let mut h = tree_harness(&dir);
    h.send(Msg::Go(dir.join("other")));
    h.send(Msg::SetAutoRefresh(true));
    let sub = h.app().side_tree.row_of(&dir.join("sub")).unwrap();
    h.click(format!("side-tree-row-{sub}-mark").as_str()).unwrap();
    wait_for(&mut h, "sub expanded", |app| {
        app.side_tree.row_of(&dir.join("sub/inner")).is_some()
    });
    wait_for(&mut h, "the watch", |app| app.watch.is_on(&dir.join("sub")));
    fs::create_dir(dir.join("sub/later")).unwrap();
    wait_for(&mut h, "the new folder", |app| {
        app.side_tree.row_of(&dir.join("sub/later")).is_some()
    });
    fs::remove_dir_all(dir.join("sub")).unwrap();
    wait_for(&mut h, "the removed folder to go", |app| {
        app.side_tree.row_of(&dir.join("sub")).is_none()
    });
    h.send(Msg::SetAutoRefresh(false));
    assert!(
        !h.app().watch.is_on(&dir),
        "nothing is watched without automatic refresh"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_expanded_again_is_read_again_and_a_name_that_is_not_utf8_opens() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = fixture("side-tree-again");
    let odd = dir.join(std::ffi::OsStr::from_bytes(b"od\xffd"));
    fs::create_dir(&odd).unwrap();
    let mut h = tree_harness(&dir);
    let row = h.app().side_tree.row_of(&odd).expect("the tree knows the real name");
    h.click(format!("side-tree-row-{row}").as_str()).unwrap();
    wait_for(&mut h, "the odd folder", |app| {
        app.tab().current == odd && !app.tab().loading
    });
    assert_eq!(h.app().error, None);
    h.click("side-tree-row-0-mark").unwrap();
    fs::create_dir(dir.join("later")).unwrap();
    h.click("side-tree-row-0-mark").unwrap();
    wait_for(&mut h, "the folder made while folded", |app| {
        app.side_tree.row_of(&dir.join("later")).is_some()
    });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recent_files_leave_no_folder_marked_in_the_sidebar() {
    let dir = fixture("side-tree-recent");
    let mut h = tree_harness(&dir);
    assert_eq!(h.app().side_tree.selected_row(), Some(0));
    h.send(Msg::ShowRecent);
    wait_for(&mut h, "recent files", |app| app.collection().is_some());
    h.settle();
    assert_eq!(h.app().side_tree.selected_row(), None);
    h.send(Msg::Go(dir.clone()));
    wait_for(&mut h, "the folder", |app| app.collection().is_none());
    h.settle();
    assert_eq!(h.app().side_tree.selected_row(), Some(0));

    h.send(Msg::AddBookmark);
    h.send(Msg::Tree(crate::side_tree::TreeMsg::Mode(SidebarMode::Places)));
    let marked = |h: &mut H| {
        let tree = h.tree().unwrap();
        let places = tree.nodes.iter().filter(|n| n.key.as_str().starts_with("place-"));
        places.filter(|n| n.state.selected).count()
    };
    h.settle();
    assert_eq!(marked(&mut h), 1, "the bookmark");
    h.send(Msg::ShowRecent);
    wait_for(&mut h, "recent files", |app| app.collection().is_some());
    h.settle();
    assert_eq!(marked(&mut h), 1, "Recent alone");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_mounted_device_is_a_root_of_the_tree_while_it_is_there() {
    use crate::devices::{Device, DeviceIcon};
    let dir = fixture("side-tree-device");
    let stick = fixture("side-tree-stick");
    let device = |name: &str, mount: Option<std::path::PathBuf>| Device {
        device: format!("/dev/{name}"),
        name: name.to_owned(),
        mount,
        ..Device::default()
    };
    let mut h = tree_harness(&dir);
    h.send(Msg::DevicesListed(vec![
        device("system", Some(dir.clone())),
        device("Unmounted", None),
        device("Stick", Some(stick.clone())),
    ]));
    h.settle();
    let roots: Vec<_> = labels(&h).into_iter().filter(|(depth, _)| *depth == 0).collect();
    assert_eq!(roots, [(0, "Root".to_owned()), (0, "Stick".to_owned())]);
    assert_eq!(h.app().side_tree.device_icon(&stick), Some(DeviceIcon::Disk));
    let row = h.app().side_tree.row_of(&stick).unwrap();
    h.click(format!("side-tree-row-{row}").as_str()).unwrap();
    wait_for(&mut h, "the stick", |app| {
        app.tab().current == stick && app.side_tree.row_of(&stick.join("sub")).is_some()
    });
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::DevicesListed(Vec::new()));
    h.settle();
    assert_eq!(h.app().side_tree.row_of(&stick), None);
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&stick).unwrap();
}
