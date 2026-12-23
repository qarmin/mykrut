//! A walk through the whole application like a user's, every step timed with the stages of its frame
//! (`just perf`, `docs/results/PERFORMANCE.md`). An ignored test, because the application is a binary without a library.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use zelazo::{
    app::{Key, Modifiers},
    test::{Harness, HarnessError, Raster, StepRecorder},
    widgets::MenuInput,
};

use crate::{
    listing::SortKey,
    menu::{Action, Group},
    model::{FileManager, Msg},
    screens,
    settings_ui::SettingsPage,
    side_tree::{SidebarMode, TREE_KEY, TreeMsg},
    tab::ViewMode,
    tests::harness_with,
    tests_screens::sandbox,
};

/// The directory `steps.tsv` goes to.
const OUT_ENV: &str = "PERF_OUT";
/// How often the whole walk is repeated: the summary takes the median of each phase.
const ROUNDS_ENV: &str = "PERF_ROUNDS";
const DEFAULT_ROUNDS: usize = 3;
const WINDOW: (u32, u32) = (1400, 900);
const FOLDER_SIZES: [usize; 2] = [10_000, 100_000];
const EXTENSIONS: [&str; 8] = ["txt", "md", "rs", "csv", "log", "zip", "json", "html"];
const WIDE_FOLDERS: usize = 200;
const SUBFOLDERS: usize = 30;
const PICTURES: u32 = 2000;
const WHEEL: f32 = 280.0;
const WHEEL_TURNS: usize = 25;
/// The tree ends after so many.
const TREE_WHEEL_TURNS: usize = 5;
const POINTER_STEPS: usize = 30;
const KEY_STEPS: usize = 20;
const MENU_AT: (f32, f32) = (600.0, 300.0);
const LONG: Duration = Duration::from_secs(60);

const PHASES: &[(&str, &str)] = &[
    ("start", "START of the application until the folder is listed"),
    ("open", "OPENING a folder"),
    ("scroll_wheel", "WHEEL over the files"),
    ("pointer_walk", "POINTER over the rows"),
    ("key_down", "CURSOR down with the keyboard"),
    ("sort", "SORTING the whole folder"),
    ("select_all", "SELECTING everything"),
    ("frame", "FRAMES of a screen of the registry built again"),
];

type Ui = Harness<FileManager>;

/// As a window with the CPU renderer runs: no comparison of frames, no log of messages.
fn window(dir: &Path) -> Ui {
    let mut h = harness_with(dir, |_| {}).size(WINDOW.0, WINDOW.1);
    h.runtime_mut().check_kept_views(false);
    h.runtime_mut().keep_log(false);
    h.set_raster(Raster::Incremental);
    h
}

fn env_or(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// A folder of `count` empty files, made once and kept in `tmp/perf/data`.
fn many_files(data: &Path, count: usize) -> PathBuf {
    let dir = data.join(format!("files-{count}"));
    fs::create_dir_all(&dir).unwrap();
    if fs::read_dir(&dir).unwrap().count() != count {
        for (i, extension) in (0..count).zip(EXTENSIONS.iter().cycle()) {
            fs::write(dir.join(format!("file {i:06}.{extension}")), b"").unwrap();
        }
    }
    dir
}

fn many_folders(data: &Path) -> PathBuf {
    let dir = data.join("folders");
    for i in 0..WIDE_FOLDERS {
        for j in 0..SUBFOLDERS {
            fs::create_dir_all(dir.join(format!("folder {i:03}/part {j:02}"))).unwrap();
        }
    }
    dir
}

/// The list of the active tab: closing a split view leaves its second tab open.
fn files_key(h: &Ui, mode: ViewMode) -> String {
    let tab = h.app().active;
    match mode {
        ViewMode::List => crate::view::files_key(tab),
        ViewMode::Grid | ViewMode::Compact => crate::grid_view::grid_key(tab),
    }
}

fn open(r: &mut StepRecorder, h: &mut Ui, phase: &str, dir: &Path) {
    r.step(h, phase, |h| {
        h.send(Msg::Go(dir.to_path_buf()));
        h.settle();
        listed(h)
    });
}

fn listed(h: &mut Ui) -> Result<(), &'static str> {
    h.wait_until(LONG, |app| app.tabs.iter().all(|t| !t.loading))
        .then_some(())
        .ok_or("the folder was not listed in time")
}

fn keys(r: &mut StepRecorder, h: &mut Ui, phase: &str, key: Key, count: usize) {
    for _ in 0..count {
        r.step(h, phase, |h| h.press_key(key, Modifiers::NONE).map(|_| ()));
    }
}

/// Scrolls, points and moves the cursor in one view of the open folder.
fn walk_files(r: &mut StepRecorder, h: &mut Ui, mode: ViewMode) {
    r.send(h, "switch_view", Msg::SetViewMode(mode));
    let key = files_key(h, mode);
    r.wheel_sweep(h, "scroll_wheel", &key, WHEEL, WHEEL_TURNS);
    r.walk_pointer(h, "pointer_walk", &key, POINTER_STEPS);
    let item = item_key(h, mode, 2);
    r.click(h, "click_item", &item);
    keys(r, h, "key_down", Key::Down, KEY_STEPS);
    keys(r, h, "key_end_home", Key::End, 1);
    keys(r, h, "key_end_home", Key::Home, 1);
}

fn item_key(h: &Ui, mode: ViewMode, item: usize) -> String {
    let kind = if mode.is_cells() { "cell" } else { "row" };
    format!("t{}-{kind}-{item}", h.app().active)
}

fn starts(r: &mut StepRecorder, home: &Path, folders: &[PathBuf]) {
    for dir in std::iter::once(home).chain(folders.iter().map(PathBuf::as_path)) {
        let mut h = None;
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        // the recorder needs a harness to read the stages from, so the first one is thrown away
        let mut carrier = window(home);
        r.step(&mut carrier, &format!("start {name}"), |_| {
            let mut started = window(dir);
            started.frame()?;
            h = Some(started);
            Ok::<(), HarnessError>(())
        });
        drop(h);
    }
}

fn big_folder(r: &mut StepRecorder, h: &mut Ui, dir: &Path) {
    let name = dir.file_name().unwrap().to_string_lossy();
    r.begin_group(&name, "");
    open(r, h, "open", dir);
    for mode in [ViewMode::Grid, ViewMode::Compact, ViewMode::List] {
        r.begin_group(&format!("{name} {mode:?}"), "");
        walk_files(r, h, mode);
    }
    r.begin_group(&name, "");
    let list = files_key(h, ViewMode::List);
    for key in [SortKey::Size, SortKey::Modified, SortKey::Kind, SortKey::Name] {
        r.send(h, "sort", Msg::SortBy(key));
    }
    r.send(h, "select_all", Msg::SelectAll);
    r.wheel_sweep(h, "scroll_all_selected", &list, WHEEL, 5);
    r.send(h, "invert_selection", Msg::InvertSelection);
    for hidden in [true, false] {
        r.send(h, "toggle_hidden", Msg::ShowHidden(hidden));
    }
    r.send(h, "open_menu", Msg::OpenMenu(MENU_AT.0, MENU_AT.1, Some(5)));
    r.walk_pointer(h, "menu_pointer", "context-menu", POINTER_STEPS);
    r.escape(h, "close_menu");
    for steps in [1, 1, -1, -1] {
        r.send(h, "zoom", Msg::Zoom(steps));
    }
    for step in 0..10 {
        r.send(h, "sidebar_resize", Msg::SidebarResize(200.0 + step as f32));
    }
    r.send(h, "refresh", Msg::Refresh);
    r.send(h, "search_open", Msg::SearchOpen);
    for text in ["0", "01", "012"] {
        r.step(h, "search_type", |h| {
            h.send(Msg::SearchEdited(text.to_owned()));
            h.wait_until(LONG, |app| app.tab().search.as_ref().is_some_and(|s| !s.searching))
                .then_some(())
                .ok_or("the search did not end")
        });
    }
    r.wheel_sweep(h, "search_scroll", &list, WHEEL, 5);
    r.send(h, "search_close", Msg::SearchClose);
    r.send(h, "split", Msg::ToggleSplit);
    r.step(h, "split", listed);
    let list = files_key(h, ViewMode::List);
    r.wheel_sweep(h, "split_scroll", &list, WHEEL, 10);
    r.send(h, "split", Msg::ToggleSplit);
}

fn tree(r: &mut StepRecorder, h: &mut Ui, folders: &Path) {
    r.begin_group("tree", "");
    open(r, h, "open", folders);
    r.send(h, "tree_mode", Msg::Tree(TreeMsg::Mode(SidebarMode::Tree)));
    r.step(h, "tree_mode", tree_listed);
    // the open folder is brought into sight at the bottom, its subfolders are below it
    r.step(h, "tree_scroll", |h| h.scroll(TREE_KEY, 0.0, WHEEL));
    let first = h.app().side_tree.row_of(folders).unwrap_or(0);
    for i in (1..=8).rev() {
        r.step(h, "tree_expand", |h| {
            h.click(format!("{TREE_KEY}-row-{}-mark", first + i).as_str())
                .map_err(|e| e.to_string())?;
            tree_listed(h).map_err(str::to_owned)
        });
    }
    r.wheel_sweep(h, "tree_scroll", TREE_KEY, WHEEL, TREE_WHEEL_TURNS);
    r.walk_pointer(h, "tree_pointer", TREE_KEY, POINTER_STEPS);
    r.send(h, "tree_mode", Msg::Tree(TreeMsg::Mode(SidebarMode::Places)));
    r.walk_pointer(h, "places_pointer", crate::places::SIDEBAR_KEY, POINTER_STEPS);
}

fn tree_listed(h: &mut Ui) -> Result<(), &'static str> {
    h.wait_until(LONG, |app| app.side_tree.pending() == 0)
        .then_some(())
        .ok_or("the tree was not read in time")
}

fn tabs(r: &mut StepRecorder, h: &mut Ui, big: &Path) {
    r.begin_group("tabs", "");
    for _ in 0..8 {
        r.send(h, "new_tab", Msg::NewTab);
    }
    open(r, h, "open_big", big);
    for _ in 0..9 {
        r.send(h, "cycle_tab", Msg::CycleTab(true));
    }
    for _ in 0..8 {
        r.send(h, "close_tab", Msg::CloseTab(1));
    }
}

/// `open` shows something that Escape closes again, with a step for the frames in between.
fn dialog(r: &mut StepRecorder, h: &mut Ui, name: &str, open: Msg) {
    r.send(h, name, open);
    r.advance(h, "fade_in", zelazo::test::FRAME_MS);
    r.escape(h, "close_dialog");
}

fn menus_and_dialogs(r: &mut StepRecorder, h: &mut Ui, home: &Path) {
    r.begin_group("menus", "");
    open(r, h, "open", &home.join("Documents"));
    for i in 0..6 {
        r.click(h, "menu_bar", &format!("menubar-{i}"));
        r.escape(h, "close_menu");
    }
    r.send(h, "item_menu", Msg::OpenMenu(MENU_AT.0, MENU_AT.1, Some(3)));
    let submenu = h
        .app()
        .menu
        .as_ref()
        .and_then(|m| m.actions.iter().position(|a| *a == Action::Group(Group::Copying)));
    if let Some(at) = submenu {
        r.send(h, "submenu", Msg::Menu(MenuInput::Open(vec![at])));
    }
    r.escape(h, "close_menu");
    r.escape(h, "close_menu");

    r.begin_group("dialogs", "");
    r.send(h, "settings", Msg::OpenSettings);
    for page in SettingsPage::ALL {
        r.send(h, "settings_page", Msg::SettingsPage(page));
    }
    r.escape(h, "close_dialog");
    dialog(r, h, "about", Msg::ShowAbout);
    dialog(r, h, "connect", Msg::StartConnect);
    dialog(r, h, "new_folder", Msg::StartNewFolder);
    r.send(h, "select_first", Msg::RowClick(3));
    screens::select(h, &["notes.txt"]);
    dialog(r, h, "rename", Msg::StartRename);
    dialog(r, h, "properties", Msg::ShowProperties);
    dialog(r, h, "compress", Msg::StartCompress);
    dialog(r, h, "quick_preview", Msg::TogglePreview);
    r.send(h, "select_all", Msg::SelectAll);
    dialog(r, h, "bulk_rename", Msg::StartBulkRename);
}

fn thumbnails(r: &mut StepRecorder, h: &mut Ui, pictures: &Path) {
    r.begin_group("pictures", "");
    open(r, h, "open", pictures);
    r.send(h, "switch_view", Msg::SetViewMode(ViewMode::Grid));
    let grid = files_key(h, ViewMode::Grid);
    for _ in 0..12 {
        r.step(h, "scroll_wheel", |h| h.scroll(grid.as_str(), 0.0, WHEEL));
        r.step(h, "thumbnails_ready", |h| {
            h.wait_until(LONG, |app| {
                let tab = app.tab();
                let mut shown = tab.visible.clone().filter_map(|i| tab.entry(i));
                shown.all(|e| app.thumbs.ready(&e.path).is_some())
            })
            .then_some(())
            .ok_or("the thumbnails did not come")
        });
    }
    r.wheel_sweep(h, "scroll_with_thumbnails", &grid, WHEEL, 10);
    let item = item_key(h, ViewMode::Grid, h.app().tab().visible.start + 2);
    r.click(h, "click_item", &item);
    r.send(h, "details_pane", Msg::ToggleDetails);
    for _ in 0..5 {
        r.step(h, "details_step", |h| {
            h.press_key(Key::Right, Modifiers::NONE).map(|_| ())
        });
    }
    r.send(h, "details_pane", Msg::ToggleDetails);
    dialog(r, h, "quick_preview", Msg::TogglePreview);
    r.send(h, "switch_view", Msg::SetViewMode(ViewMode::List));
}

/// What a whole new frame of every registered screen costs, with small folders: the price of the widgets themselves.
fn every_screen(r: &mut StepRecorder, home: &Path) {
    r.begin_group("screens", "");
    for screen in screens::all() {
        let mut h = window(home);
        screen.show(&mut h, home);
        for _ in 0..3 {
            r.step(&mut h, screen.id, |h| {
                h.send(Msg::Nop);
                h.frame().map(|_| ())
            });
        }
    }
}

#[test]
#[ignore = "performance walk, run by `just perf`"]
fn perf_scenarios() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tmp/perf");
    let out = std::env::var_os(OUT_ENV).map_or_else(|| base.join("manual"), PathBuf::from);
    let data = base.join("data");
    fs::create_dir_all(&data).unwrap();
    let data = data.canonicalize().unwrap();
    let mut r = StepRecorder::new(&out, PHASES).unwrap();
    r.log("making the folders");
    let big: Vec<_> = FOLDER_SIZES.iter().map(|count| many_files(&data, *count)).collect();
    let folders = many_folders(&data);
    let pictures = crate::mock_images::ensure(PICTURES).unwrap().canonicalize().unwrap();
    let (root, home) = sandbox("perf");
    for round in 0..env_or(ROUNDS_ENV, DEFAULT_ROUNDS) {
        r.begin_group("start", &format!("round {round}"));
        starts(&mut r, &home, &big);
        let mut h = window(&home);
        for dir in &big {
            big_folder(&mut r, &mut h, dir);
        }
        tree(&mut r, &mut h, &folders);
        tabs(&mut r, &mut h, big.last().unwrap());
        menus_and_dialogs(&mut r, &mut h, &home);
        thumbnails(&mut r, &mut h, &pictures);
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    }
    every_screen(&mut r, &home);
    r.finish();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(r.failures(), 0, "steps failed, see the log above");
}
