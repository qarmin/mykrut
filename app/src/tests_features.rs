use std::fs;

use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
};

#[test]
fn open_with_runs_a_typed_command_on_the_selection() {
    let dir = fixture("openwith");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_some());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let copy = dir.join("copied.txt");
    h.send(Msg::OpenWithCommand(format!("cp %f {}", copy.display())));
    h.send(Msg::OpenWithRun);
    h.settle();
    assert!(h.app().open_with.is_none());
    wait_for(&mut h, "the command", |_| copy.exists());
    assert_eq!(fs::read(&copy).unwrap(), b"hello");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn open_with_needs_a_selection_and_closes_with_escape() {
    let dir = fixture("openwith-dir");
    let mut h = harness(&dir);
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_none());
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    assert!(h.app().open_with.is_some());
    h.press_key(Key::Escape, zelazo::app::Modifiers::NONE).unwrap();
    h.settle();
    assert!(h.app().open_with.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/open_with.png for a visual check"]
fn open_with_screenshot() {
    let dir = fixture("openwith-shot");
    let mut h = harness(&dir);
    h.click("t0-row-1").unwrap();
    h.send(Msg::ShowOpenWith);
    h.settle();
    h.save_png(std::path::Path::new("../tmp/open_with.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

fn sample_devices(dir: &std::path::Path) -> Vec<crate::devices::Device> {
    use crate::devices::Device;
    vec![
        Device {
            device: "/dev/sdb1".into(),
            name: "Stick".into(),
            mount: Some(dir.to_path_buf()),
            size: 8_000_000,
            space: Some(mykrut_core::disk_space::DiskSpace {
                free: 4_800_000,
                total: 8_000_000,
            }),
            can_eject: true,
            ..Device::default()
        },
        Device {
            device: "/dev/sdc1".into(),
            name: "Spare".into(),
            mount: None,
            size: 500,
            ..Device::default()
        },
    ]
}

#[test]
fn mounted_device_in_the_sidebar_navigates_and_is_drawn_without_diagnostics() {
    let dir = fixture("devices");
    let other = fixture("devices-other");
    let mut h = harness(&other);
    h.send(Msg::DevicesListed(sample_devices(&dir)));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("place-2000").unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.rect("eject-0").unwrap();
    h.rect("device-0-usage").unwrap();
    h.save_png(std::path::Path::new("../tmp/devices.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn new_file_creates_an_empty_file_and_refuses_to_overwrite() {
    let dir = fixture("newfile");
    let mut h = harness(&dir);
    h.send(Msg::StartNewFile);
    h.settle();
    assert_eq!(h.app().dialog, Some(crate::model::Dialog::NewFile));
    h.send(Msg::DialogInput("fresh.txt".to_owned()));
    h.send(Msg::DialogOk);
    wait_for(&mut h, "the new file", |_| dir.join("fresh.txt").exists());
    assert_eq!(fs::read(dir.join("fresh.txt")).unwrap(), b"");
    h.send(Msg::StartNewFile);
    h.send(Msg::DialogInput("a.txt".to_owned()));
    h.send(Msg::DialogOk);
    h.settle();
    h.advance(100);
    h.settle();
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"hello");
    assert_eq!(
        h.app().dialog,
        Some(crate::model::Dialog::NewFile),
        "a name already in the folder keeps the dialog open"
    );
    assert!(!h.is_enabled("dialog-ok").unwrap());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hidden_columns_disappear_from_header_and_rows() {
    let dir = fixture("columns");
    let mut h = harness(&dir);
    h.rect("t0-sort-1").unwrap();
    h.rect("t0-row-0-kind").unwrap();
    h.send(Msg::SetColumn(crate::columns::Column::Size, false));
    h.send(Msg::SetColumn(crate::columns::Column::Kind, false));
    h.settle();
    h.rect("t0-sort-1").unwrap_err();
    h.rect("t0-row-0-size").unwrap_err();
    h.rect("t0-row-0-kind").unwrap_err();
    h.rect("t0-row-0-modified").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn auto_refresh_picks_up_new_files_only_when_enabled() {
    let dir = fixture("watch");
    let mut h = harness(&dir);
    h.send(Msg::SetAutoRefresh(true));
    h.send(Msg::Refresh);
    h.settle();
    fs::write(dir.join("new.txt"), b"x").unwrap();
    wait_for(&mut h, "the watcher", |a| {
        a.tab().entries().any(|e| e.name() == "new.txt")
    });
    assert!(h.app().tab().entries().any(|e| e.name() == "new.txt"));
    h.send(Msg::SetAutoRefresh(false));
    for _ in 0..20 {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    fs::write(dir.join("later.txt"), b"x").unwrap();
    for _ in 0..20 {
        h.settle();
        h.advance(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!h.app().tab().entries().any(|e| e.name() == "later.txt"));
    fs::remove_dir_all(&dir).unwrap();
}

pub(crate) fn wait_idle(h: &mut zelazo::test::Harness<crate::model::FileManager>) {
    for _ in 0..10 {
        h.settle();
        h.advance(30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn dragging_the_sidebar_divider_resizes_the_sidebar() {
    let dir = fixture("sidebar_divider");
    let mut h = harness(&dir);
    let before = h.app().sidebar_px;
    h.drag("body-divider", "t0-files-pane").unwrap();
    h.settle();
    assert!(h.app().sidebar_px > before, "{before} -> {}", h.app().sidebar_px);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.save_png(std::path::Path::new("../tmp/sidebar.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sidebar_shows_the_mode_switch_and_root_usage() {
    let dir = fixture("places-title");
    let mut h = harness(&dir);
    h.settle();
    h.rect("sidebar-modes-0").unwrap();
    h.rect("root-usage").unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn alt_shortcuts_navigate_like_a_browser() {
    let dir = fixture("alt-keys");
    let mut h = harness(&dir);
    let alt = zelazo::app::Modifiers::ALT;
    h.send(Msg::Go(dir.join("sub")));
    h.settle();
    h.press_key(Key::Left, alt).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.press_key(Key::Right, alt).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    h.press_key(Key::Up, alt).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    h.click("t0-row-1").unwrap();
    h.press_key(Key::Enter, alt).unwrap();
    h.settle();
    assert!(h.app().properties.is_some());
    h.press_key(Key::Escape, zelazo::app::Modifiers::NONE).unwrap();
    h.press_key(Key::Home, alt).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dirs::home_dir().unwrap());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_keys_of_nemo_choose_the_view_the_other_pane_and_a_new_window() {
    let dir = fixture("nemo-keys");
    let mut h = harness(&dir);
    let ctrl = zelazo::app::Modifiers::CTRL;
    for (digit, mode) in [('1', ViewMode::Grid), ('3', ViewMode::Compact), ('2', ViewMode::List)] {
        h.press_key(Key::Char(digit), ctrl).unwrap();
        h.settle();
        assert_eq!(h.app().tab().mode, mode);
    }
    h.press_key(Key::Char('n'), ctrl).unwrap();
    assert_eq!(
        crate::spawn::OPENED_WINDOWS.with(std::cell::RefCell::take),
        std::slice::from_ref(&dir)
    );
    h.send(Msg::ToggleSplit);
    h.settle();
    let panes = h.app().split.unwrap();
    let first = h.app().active;
    for expected in [panes[usize::from(panes[0] == first)], first] {
        h.press_key(Key::F(6), Modifiers::NONE).unwrap();
        h.settle();
        assert_eq!(h.app().active, expected);
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn closing_the_last_tab_closes_the_window() {
    let dir = fixture("last-tab");
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.settle();
    h.press_key(Key::Char('w'), Modifiers::CTRL).unwrap();
    h.settle();
    assert_eq!(h.app().tabs.len(), 1);
    assert!(!h.take_quit());
    h.press_key(Key::Char('w'), Modifiers::CTRL).unwrap();
    h.settle();
    assert!(h.take_quit());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_long_path_keeps_its_end_and_jumps_through_the_ellipsis() {
    let dir = fixture("long-crumbs");
    let deep = dir.join("a/b/c/d/e/f/g");
    fs::create_dir_all(&deep).unwrap();
    let mut h = harness(&dir);
    h.resize(700, 600);
    h.send(Msg::Go(deep.clone()));
    h.settle();
    assert!(h.rect("crumb-more").is_ok(), "the start of a long path is folded");
    let last = deep.components().count() - 1;
    assert!(
        h.rect(format!("crumb-{last}").as_str()).is_ok(),
        "the end stays visible"
    );
    h.rect("crumb-0").unwrap_err();
    h.click("crumb-more").unwrap();
    h.settle();
    assert!(h.app().tab().current.starts_with(&dir) || dir.starts_with(&h.app().tab().current));
    assert!(h.app().tab().current.components().count() < deep.components().count());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_selection_is_given_in_listing_order_whether_few_or_many_items_are_selected() {
    let dir = fixture("selection-order");
    for i in 0..30 {
        fs::write(dir.join(format!("{i:02}.txt")), b"").unwrap();
    }
    let mut h = harness(&dir);
    let names = |h: &zelazo::test::Harness<crate::model::FileManager>| -> Vec<String> {
        let tab = h.app().tab();
        tab.selected_entries().iter().map(|e| e.name().to_owned()).collect()
    };
    assert_eq!(names(&h), Vec::<String>::new());
    crate::screens::select(&mut h, &["20.txt", "03.txt", "sub"]);
    assert_eq!(names(&h), ["sub", "03.txt", "20.txt"]);
    h.send(Msg::SelectAll);
    let all: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(all.len(), 32);
    assert_eq!(names(&h), all);
    fs::remove_dir_all(&dir).unwrap();
}
