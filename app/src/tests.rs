use std::fs;

use zelazo::test::Harness;

use crate::model::{FileManager, Msg};

/// Where tests put their files: below the workspace `tmp/`, on the same file system as the trash `isolate_cache` sets
/// up, so a test that trashes a file never reaches a trash on another mount.
pub(crate) fn test_root() -> std::path::PathBuf {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tmp/test_out/app");
    fs::create_dir_all(&root).unwrap();
    // the trash records canonical paths, and undo looks the original path up there
    root.canonicalize().unwrap()
}

pub(crate) fn fixture(name: &str) -> std::path::PathBuf {
    let dir = crate::tests::test_root().join(format!("mykrut-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), b"hello").unwrap();
    fs::write(dir.join(".hidden"), b"").unwrap();
    dir
}

pub(crate) fn isolate_cache() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let cache = crate::tests::test_root().join(format!("mykrut-cache-{}", std::process::id()));
        // SAFETY: runs once before any harness is built; tests only read the variable afterwards.
        unsafe { std::env::set_var("XDG_CACHE_HOME", &cache) };
        // SAFETY: as above.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", cache.join("config")) };
        // SAFETY: as above; keeps the trash of tests away from the real one.
        unsafe { std::env::set_var("XDG_DATA_HOME", cache.join("data")) };
    });
    crate::settings::TEST_CONFIG.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            *c = Some(
                crate::tests::test_root()
                    .join(format!("mykrut-cache-{}", std::process::id()))
                    .join(format!("cfg{n}")),
            );
        }
    });
}

/// Held by the test that empties the trash all tests share, and by those that look into it.
pub(crate) fn trash_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Held while a test adds applications to the folder all tests share, or compares the list of them.
pub(crate) fn applications_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn harness(dir: &std::path::Path) -> Harness<FileManager> {
    harness_with(dir, |_| {})
}

/// [`harness`] with `adjust` applied to the model before the first frame (the harness gives no mutable model later).
pub(crate) fn harness_with(dir: &std::path::Path, adjust: impl FnOnce(&mut FileManager)) -> Harness<FileManager> {
    isolate_cache();
    let mut app = FileManager::new(dir.to_path_buf());
    // a test or explorer run that switched the sidebar saved the mode in this thread's settings
    app.side_tree.mode = crate::side_tree::SidebarMode::Places;
    // an explorer run on the settings may have bound keys in this thread's shortcuts.toml
    app.keymap = crate::keymap::Keymap::default();
    app.starred = crate::path_set::PathSet::default();
    app.pinned = crate::path_set::PathSet::default();
    app.folder_colors = crate::folder_color::FolderColors::default();
    app.folder_pictures = crate::folder_picture::FolderPictures::default();
    app.show_details = false;
    // tests reload when they mean to; the watcher tests turn it on
    app.auto_refresh = false;
    // an explorer run may have picked another language in this thread's settings
    app.language = crate::i18n::LanguageChoice::System;
    crate::i18n::set_language(crate::i18n::Language::English);
    app.icon_style = crate::icons::IconStyle::Colored;
    crate::icons::set_style(crate::icons::IconStyle::Colored);
    app.places = crate::places::standard_places();
    let defaults = crate::settings::PersistedSettings::default();
    app.columns = crate::columns::shown_in(&defaults);
    app.col_widths = crate::columns::widths_in(&defaults);
    app.behavior.restore_tabs = false;
    adjust(&mut app);
    app.show_hidden = false;
    app.show_sidebar = true;
    app.tab_mut().mode = crate::tab::ViewMode::List;
    app.default_view = crate::tab::ViewMode::List;
    app.folder_views.clear();
    app.folder_sorts.clear();
    app.behavior.expandable = false;
    app.behavior.grid_caption = crate::grid_caption::GridCaption::Nothing;
    // full dates: golden trees mask texts that start with one
    app.behavior.date_format = crate::date_format::DateFormat::Full;
    app.default_sort = crate::listing::Sort::default();
    app.tab_mut().sort = crate::listing::Sort::default();
    let inbox = app.inbox.clone();
    let shared = app.thumbs.shared.clone();
    let theme = app.theme_choice();
    let mut h = Harness::new(app)
        .theme_choice(theme)
        .size(900, 600)
        .listen(&inbox)
        .assets(crate::icons::assets(shared));
    h.send(Msg::Refresh);
    h.settle();
    // Folder counts arrive on their own; a test starts once they are in, like the screens do.
    h.wait_until(std::time::Duration::from_secs(20), |app| app.counts_pending() == 0);
    h.settle();
    h
}

pub(crate) fn wait_for(h: &mut Harness<FileManager>, what: &str, cond: impl FnMut(&FileManager) -> bool) {
    assert!(
        h.wait_until(std::time::Duration::from_secs(20), cond),
        "timed out waiting for {what}"
    );
}

#[test]
fn lists_a_directory_without_hidden_files_and_draws_without_diagnostics() {
    let dir = fixture("list");
    let mut h = harness(&dir);
    let names: Vec<_> = h.app().tab().entries().map(|e| e.name().to_owned()).collect();
    assert_eq!(names, ["sub", "a.txt"]);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn double_click_enters_a_folder_and_up_returns() {
    let dir = fixture("nav");
    let mut h = harness(&dir);
    h.click_times("t0-row-0", 2).unwrap();
    h.settle();
    assert_eq!(h.app().tab().current, dir.join("sub"));
    h.send(Msg::Up);
    h.settle();
    assert_eq!(h.app().tab().current, dir);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hidden_toggle_shows_dotfiles() {
    let dir = fixture("hidden");
    let mut h = harness(&dir);
    h.send(Msg::ShowHidden(true));
    h.settle();
    assert_eq!(h.app().tab().len(), 3);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/screenshot.png for a visual check"]
fn screenshot() {
    let dir = fixture("shot");
    let mut h = harness(&dir);
    std::fs::create_dir_all("../tmp").unwrap();
    h.save_png(std::path::Path::new("../tmp/screenshot.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
