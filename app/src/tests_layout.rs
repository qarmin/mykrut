//! The parts of the window fill it exactly, whatever its size, scale and frame: the status bar is the lowest thing with
//! nothing below it, the sidebar ends where the status bar starts and scrolls on its own, and switching between the
//! places and the tree moves nothing around it.

use zelazo::{app::WindowFrame, layout::Rect, test::Harness};

use crate::{
    model::{FileManager, Msg},
    places::{PLACES_KEY, SIDEBAR_KEY},
    screens,
    side_tree::{MODES_KEY, SidebarMode, TREE_KEY, TreeMsg},
    tests::{harness, harness_with, wait_for},
    tests_screens::sandbox,
};

type H = Harness<FileManager>;

/// Rounding of the layout to whole pixels, at a scale where a unit is less than one.
const TOLERANCE: f32 = 0.51;
const MENU_BAR: &str = "menubar";
const TOOLBAR: &str = "toolbar";
const STATUS_BAR: &str = "status-bar";
const STATUS_RULE: &str = "status-rule";
/// "Connect to server...", the last entry without devices.
const LAST_PLACE: &str = "place-1499";
const TITLE_BAR: &str = "window-frame-title";

const NO_FRAME: WindowFrame = WindowFrame {
    own_decorations: false,
    maximized: false,
};
const OWN_FRAME: WindowFrame = WindowFrame {
    own_decorations: true,
    maximized: false,
};
const OWN_FRAME_MAXIMIZED: WindowFrame = WindowFrame {
    own_decorations: true,
    maximized: true,
};
const FRAMES: [WindowFrame; 3] = [NO_FRAME, OWN_FRAME, OWN_FRAME_MAXIMIZED];

/// Window sizes in pixels with their scale: usual, tall, short, narrow, wide, and big screens with big text.
const WINDOWS: [(u32, u32, f32); 8] = [
    (1100, 700, 1.0),
    (1100, 1400, 1.0),
    (1000, 450, 1.0),
    (640, 700, 1.0),
    (2560, 1000, 1.0),
    (1375, 875, 1.25),
    (2200, 1400, 2.0),
    (800, 1800, 1.25),
];
/// For every screen of the registry, where the whole matrix would take minutes.
const FEW_POSES: [((u32, u32, f32), WindowFrame); 3] = [
    ((1100, 700, 1.0), NO_FRAME),
    ((1000, 450, 1.0), OWN_FRAME),
    ((1375, 1500, 1.25), OWN_FRAME_MAXIMIZED),
];
const WHOLE_MATRIX: [&str; 5] = [
    screens::id::LIST,
    screens::id::GRID,
    screens::id::SPLIT,
    screens::id::SIDE_TREE,
    screens::id::DEVICES,
];

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn bottom(rect: Rect) -> f32 {
    rect.y + rect.height
}

fn place(h: &mut H, (width, height, scale): (u32, u32, f32), frame: WindowFrame) {
    h.set_scale(scale);
    h.resize(width, height);
    h.set_window_frame(frame);
    h.settle();
}

/// What is wrong with the frame around the files, empty when the window is filled as it should be.
fn faults(h: &mut H, (width, height, scale): (u32, u32, f32)) -> Vec<String> {
    let (width, height) = (width as f32 / scale, height as f32 / scale);
    let status = h.rect(STATUS_BAR).unwrap();
    let mut out = Vec::new();
    if !close(h.rect("status-bar").unwrap().height, crate::status_bar::HEIGHT) {
        out.push("the status bar is higher than usual".to_owned());
    }
    if !close(bottom(status), height) {
        out.push(format!("status bar ends at {} of {height}", bottom(status)));
    }
    if !close(status.width, width) {
        out.push(format!("status bar is {} wide of {width}", status.width));
    }
    let rule = h.rect(STATUS_RULE).unwrap();
    if !close(bottom(rule), status.y) {
        out.push(format!(
            "line above the status bar ends at {}, not {}",
            bottom(rule),
            status.y
        ));
    }
    if let Ok(sidebar) = h.rect(SIDEBAR_KEY)
        && !close(bottom(sidebar), rule.y)
    {
        out.push(format!(
            "sidebar ends at {}, the status bar starts at {}",
            bottom(sidebar),
            rule.y
        ));
    }
    if let Ok(modes) = h.rect(MODES_KEY)
        && !close(bottom(modes), rule.y)
    {
        out.push(format!(
            "the switch of the sidebar ends at {}, not {}",
            bottom(modes),
            rule.y
        ));
    }
    out
}

fn frame_parts(h: &mut H) -> Vec<(&'static str, Rect)> {
    let title = h.rect(TITLE_BAR).ok().map(|rect| (TITLE_BAR, rect));
    let bars = [MENU_BAR, TOOLBAR, SIDEBAR_KEY, STATUS_BAR].map(|key| (key, h.rect(key).unwrap()));
    title.into_iter().chain(bars).collect()
}

#[test]
fn the_status_bar_is_the_lowest_thing_of_every_window() {
    let (root, home) = sandbox("layout");
    let mut problems = Vec::new();
    for screen in screens::all() {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        let poses: Vec<_> = if WHOLE_MATRIX.contains(&screen.id) {
            WINDOWS
                .iter()
                .flat_map(|&window| FRAMES.map(|frame| (window, frame)))
                .collect()
        } else {
            FEW_POSES.to_vec()
        };
        for (window, frame) in poses {
            place(&mut h, window, frame);
            for fault in faults(&mut h, window) {
                problems.push(format!("{} {window:?} {frame:?}: {fault}", screen.id));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        problems.is_empty(),
        "{} faults\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn switching_between_places_and_tree_moves_nothing_around_the_sidebar() {
    let (root, home) = sandbox("layout-modes");
    let mut h = harness(&home);
    let mut problems = Vec::new();
    for window in WINDOWS {
        for frame in FRAMES {
            place(&mut h, window, frame);
            let mut before = None;
            for mode in [SidebarMode::Places, SidebarMode::Tree, SidebarMode::Places] {
                h.send(Msg::Tree(TreeMsg::Mode(mode)));
                h.settle();
                assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
                let parts = frame_parts(&mut h);
                let before = before.get_or_insert_with(|| parts.clone());
                if *before != parts {
                    problems.push(format!("{window:?} {frame:?} {mode:?}: {before:?} became {parts:?}"));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn scroll_room(h: &mut H, key: &str) -> f32 {
    let tree = h.tree().unwrap();
    let node = tree.nodes.iter().find(|node| node.key.as_str() == key).unwrap();
    node.scroll.as_ref().map_or(0.0, |scroll| scroll.max_y)
}

#[test]
fn a_sidebar_with_more_than_fits_scrolls_to_its_last_entry_in_both_modes() {
    let (root, home) = sandbox("layout-scroll");
    for i in 0..60 {
        std::fs::create_dir_all(home.join(format!("folder-{i:02}"))).unwrap();
    }
    let tree_root = home.clone();
    let mut h = harness_with(&home, move |app| {
        for i in 0..30 {
            app.bookmarks
                .upsert(&format!("mark {i}"), &tree_root.join(format!("folder-{i:02}")));
        }
        app.side_tree.set_roots(vec![("Root".to_owned(), tree_root)]);
    });
    for window in WINDOWS {
        for frame in FRAMES {
            place(&mut h, window, frame);
            h.send(Msg::Tree(TreeMsg::Mode(SidebarMode::Places)));
            h.settle();
            assert!(scroll_room(&mut h, PLACES_KEY) > 0.0, "places, {window:?} {frame:?}");
            h.scroll(PLACES_KEY, 0.0, 10_000.0).unwrap();
            h.settle();
            let (last, list) = (h.rect(LAST_PLACE).unwrap(), h.rect(PLACES_KEY).unwrap());
            assert!(
                bottom(last) <= bottom(list),
                "{last:?} is below {list:?}, {window:?} {frame:?}"
            );

            h.send(Msg::Tree(TreeMsg::Mode(SidebarMode::Tree)));
            wait_for(&mut h, "tree listed", |app| app.side_tree.pending() == 0);
            h.settle();
            assert!(scroll_room(&mut h, TREE_KEY) > 0.0, "tree, {window:?} {frame:?}");
            let (tree, sidebar) = (h.rect(TREE_KEY).unwrap(), h.rect(SIDEBAR_KEY).unwrap());
            assert!(
                bottom(tree) <= bottom(sidebar),
                "{tree:?} is below {sidebar:?}, {window:?} {frame:?}"
            );
            let modes = h.rect(MODES_KEY).unwrap();
            assert!(bottom(tree) <= modes.y, "{tree:?} is over the switch {modes:?}");
            assert_eq!(faults(&mut h, window), Vec::<String>::new(), "{window:?} {frame:?}");
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// Only over the files something is added, as in the trash of Nemo.
#[test]
fn folders_with_a_bar_of_their_own_move_nothing_around_the_files() {
    let (root, home) = sandbox("layout-bars");
    let trash = mykrut_core::trash_io::trash_files_dir().unwrap();
    std::fs::create_dir_all(&trash).unwrap();
    let states: [(&str, Msg); 6] = [
        ("documents", Msg::Go(home.join("Documents"))),
        ("recent", Msg::ShowRecent),
        ("starred", Msg::ShowStarred),
        ("trash", Msg::Go(trash)),
        ("search", Msg::SearchOpen),
        ("home", Msg::Go(home.clone())),
    ];
    for window in [(1100, 700, 1.0), (640, 450, 1.0), (2200, 1400, 2.0)] {
        for split in [false, true] {
            let mut h = harness(&home);
            place(&mut h, window, OWN_FRAME);
            if split {
                h.send(Msg::ToggleSplit);
                h.settle();
            }
            let before = frame_parts(&mut h);
            for (name, msg) in &states {
                h.send(msg.clone());
                wait_for(&mut h, name, |app| {
                    !app.tab().loading && app.tab().search.as_ref().is_none_or(|s| !s.searching)
                });
                h.settle();
                assert!(
                    h.diagnostics().unwrap().is_empty(),
                    "{name} {window:?}: {:?}",
                    h.diagnostics()
                );
                assert_eq!(frame_parts(&mut h), before, "{name} {window:?} split {split}");
                assert_eq!(
                    faults(&mut h, window),
                    Vec::<String>::new(),
                    "{name} {window:?} split {split}"
                );
                let pane = h.app().active;
                if let Ok(bar) = h.rect(format!("t{pane}-folder-bar").as_str()) {
                    let sidebar = h.rect(SIDEBAR_KEY).unwrap();
                    assert!(
                        bar.x >= sidebar.x + sidebar.width,
                        "{name}: {bar:?} is over {sidebar:?}"
                    );
                } else {
                    assert!(matches!(*name, "documents" | "home"), "{name} has no bar");
                }
            }
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_bar_of_the_other_pane_acts_on_its_own_pane() {
    let (root, home) = sandbox("layout-split-bars");
    let mut h = harness(&home);
    h.send(Msg::ToggleSplit);
    h.settle();
    let [left, right] = h.app().split.unwrap();
    for pane in [left, right] {
        h.send(Msg::Activate(pane, Box::new(Msg::ShowRecent)));
        h.settle();
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    assert_eq!(h.app().active, right);
    h.click(format!("t{left}-search-close").as_str()).unwrap();
    h.settle();
    assert!(h.app().tab_at(left).search.is_none());
    assert!(h.app().tab_at(right).search.is_some());
    assert_eq!(h.app().active, left);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn tabs_and_split_views_change_only_the_files_area() {
    let (root, home) = sandbox("layout-tabs");
    for window in WINDOWS {
        let mut h = harness(&home);
        place(&mut h, window, OWN_FRAME);
        let before = frame_parts(&mut h);
        for (name, msg) in [
            ("a tab", Msg::NewTab),
            ("another tab", Msg::NewTab),
            ("split", Msg::ToggleSplit),
            ("a tab in a pane", Msg::NewTab),
            ("split closed", Msg::ToggleSplit),
        ] {
            h.send(msg);
            wait_for(&mut h, name, |app| app.tabs.iter().all(|tab| !tab.loading));
            h.settle();
            assert!(h.diagnostics().unwrap().is_empty(), "{name}: {:?}", h.diagnostics());
            assert_eq!(frame_parts(&mut h), before, "{name} {window:?}");
            assert_eq!(faults(&mut h, window), Vec::<String>::new(), "{name} {window:?}");
            let (strip, sidebar) = (h.rect("tab-strip").unwrap(), h.rect(SIDEBAR_KEY).unwrap());
            assert!(
                strip.x >= sidebar.x + sidebar.width,
                "{name}: {strip:?} over {sidebar:?}"
            );
            assert!(strip.y >= bottom(h.rect(TOOLBAR).unwrap()), "{name}: {strip:?}");
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_narrow_window_keeps_the_current_folder_and_the_settings_in_the_toolbar() {
    let (root, home) = sandbox("narrow");
    let folder = home.join("Documents");
    let current = format!("crumb-{}", folder.components().count() - 1);
    for width in [480_u32, 560, 640, 760, 900] {
        let mut h = harness(&folder);
        place(&mut h, (width, 600, 1.0), NO_FRAME);
        let settings = h.rect("settings").unwrap();
        assert!(settings.x + settings.width <= width as f32, "{width}: {settings:?}");
        let (strip, crumb) = (h.rect("crumb-strip").unwrap(), h.rect(current.as_str()).unwrap());
        assert!(
            crumb.x >= strip.x && crumb.x + crumb.width <= strip.x + strip.width + TOLERANCE,
            "{width}: {crumb:?} in {strip:?}"
        );
        let problems = h.diagnostics().unwrap();
        assert!(problems.is_empty(), "{width}: {problems:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn many_transfers_leave_room_for_the_files() {
    use mykrut_core::copy_progress::Op;

    use crate::transfer::{ProgressView, Transfer};
    let dir = crate::tests::fixture("layout-transfers");
    let mut h = harness_with(&dir, |app| {
        app.transfers = (0..12)
            .map(|id| {
                let mut transfer = Transfer::preview(Op::Copy, ProgressView::default());
                transfer.id = id;
                transfer.label = format!("item {id} to Documents");
                transfer
            })
            .collect();
    });
    h.settle();
    let files = h.rect(crate::view::files_key(0).as_str()).unwrap();
    assert!(files.height > 200.0, "{files:?}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_button_of_the_status_bar_and_the_zoom_bars_fit_in_a_narrow_window() {
    use crate::{i18n::Language, screens_preview::Preview, zoom_strip::STRIP};
    let dir = crate::tests::fixture("layout-status");
    let mut problems = Vec::new();
    for language in [Language::English, Language::Polish] {
        let mut h = harness(&dir);
        h.send(Msg::Preview(Preview::Language(language)));
        h.send(Msg::Preview(Preview::History(screens::history_sample())));
        h.send(Msg::Preview(Preview::UndoOffer(dir.join("a.txt"))));
        h.send(Msg::Preview(Preview::Connecting("sftp://box/".to_owned())));
        h.send(Msg::Preview(Preview::Deleting(3)));
        for width in (480_u32..1100).step_by(23) {
            place(&mut h, (width, 600, 1.0), NO_FRAME);
            let parts = [
                "status-free",
                "status",
                crate::remote::STOP_CONNECTING,
                crate::deleting::CANCEL_DELETE_BUTTON,
                crate::undo::UNDO_OFFER_BUTTON,
                "status-history",
                STRIP,
            ]
            .map(|key| (key, h.rect(key).unwrap()));
            for pair in parts.windows(2) {
                if let [(before, a), (after, b)] = pair
                    && a.x + a.width > b.x + TOLERANCE
                {
                    problems.push(format!("{language:?} {width}: {before} {a:?} is over {after} {b:?}"));
                }
            }
            let strip = parts[6].1;
            if strip.x + strip.width > width as f32 + TOLERANCE {
                problems.push(format!("{language:?} {width}: the zoom bars are cut, {strip:?}"));
            }
            let found = h.diagnostics().unwrap();
            if !found.is_empty() {
                problems.push(format!("{language:?} {width}: {found:?}"));
            }
        }
    }
    crate::i18n::set_language(Language::English);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// As many folders as have room, whatever their letters: wide ones are not cut and narrow ones do not fold too early.
#[test]
fn the_path_bar_folds_only_what_has_no_room() {
    let dir = crate::tests::fixture("layout-crumbs");
    for name in ["WWWWWWWWWW", "iiiiiiiiiiiiiiii"] {
        let deep = dir.join(name).join(name).join(name).join(name);
        std::fs::create_dir_all(&deep).unwrap();
        let mut h = harness(&deep);
        let count = deep.components().count();
        for width in (560_u32..1500).step_by(60) {
            place(&mut h, (width, 600, 1.0), NO_FRAME);
            let strip = h.rect("crumb-strip").unwrap();
            let shown: Vec<Rect> = (0..count)
                .filter_map(|index| h.rect(format!("crumb-{index}").as_str()).ok())
                .collect();
            let (first, last) = (shown.first().unwrap(), shown.last().unwrap());
            let end = last.x + last.width;
            assert!(
                end <= strip.x + strip.width + TOLERANCE,
                "{name} {width}: {last:?} in {strip:?}"
            );
            // while the next folder is one more of the same name
            if let Ok(more) = h.rect("crumb-more")
                && shown.len() < 4
            {
                let left = strip.x + strip.width - end;
                assert!(
                    left < first.width.max(last.width) * 1.2 + more.width,
                    "{name} {width}: {left} is left"
                );
            }
            assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
