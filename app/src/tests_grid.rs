use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use imagia::{ColorType, Image};
use zelazo_app::{Key, Modifiers};

use crate::model::Msg;
use crate::tab::ViewMode;
use crate::tests::{fixture, harness};

fn write_png(path: &Path, w: u32, h: u32, rgb: [u8; 3]) {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..w * h {
        data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let image = Image::from_u8(w, h, ColorType::Rgba, data).unwrap();
    fs::write(path, image.to_png().unwrap()).unwrap();
}

fn grid_fixture(name: &str, images: usize) -> std::path::PathBuf {
    let dir = fixture(name);
    for i in 0..images {
        write_png(
            &dir.join(format!("img{i:03}.png")),
            640,
            480,
            [(i * 20 % 255) as u8, 120, 200],
        );
    }
    dir
}

#[test]
fn grid_mode_loads_thumbnails_and_draws_them() {
    let dir = grid_fixture("grid", 6);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        h.settle();
        let app = h.app();
        let loaded = app
            .tab()
            .entries()
            .filter(|e| app.thumbs.ready(&e.path).is_some())
            .count();
        if loaded == 6 {
            break;
        }
        assert!(Instant::now() < deadline, "only {loaded} thumbnails loaded");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(h.app().thumbs.in_flight(), 0);
    assert!(h.app().thumbs.used_bytes() > 0);
    let row = h.app().tab().entries().position(|e| e.name() == "img002.png").unwrap();
    h.rect(format!("t0-cell-{row}-thumb").as_str()).unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn grid_keyboard_moves_by_rows_and_columns() {
    let dir = grid_fixture("gridkeys", 30);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    assert_eq!(h.app().tab().mode, ViewMode::Grid);
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(0));
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(1));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    let cols = h.app().tab().cursor.unwrap() - 1;
    assert!(cols >= 2, "columns {cols}");
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(cols));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn thumbnail_memory_is_kept_under_the_budget() {
    let dir = grid_fixture("budget", 12);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    let paths: Vec<_> = h.app().tab().entries().map(|e| e.path.clone()).collect();
    let mut thumbs = crate::thumbs::Thumbs::new(zelazo_raster_cpu::SharedAssets::new(), 1);
    for path in &paths {
        thumbs.finished(
            path.clone(),
            Some(crate::thumbs::Ready {
                source: "x".into(),
                width: 256,
                height: 256,
            }),
        );
    }
    assert!(thumbs.used_bytes() > 1024 * 1024);
    let _ = thumbs.pump(&[(0, h.app().tab())]);
    assert!(
        thumbs.used_bytes() <= 1024 * 1024 + 256 * 256 * 4 * 200,
        "evicted far entries only"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "writes tmp/screenshot_grid.png"]
fn screenshot_grid() {
    let dir = grid_fixture("shotgrid", 14);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    let deadline = Instant::now() + Duration::from_secs(20);
    while h.app().thumbs.in_flight() > 0 || h.app().thumbs.used_bytes() == 0 {
        h.settle();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    h.settle();
    h.send(Msg::RowDown {
        row: 3,
        modifiers: Modifiers::NONE,
        clicks: 1,
    });
    h.settle();
    h.save_png(Path::new("../tmp/screenshot_grid.png")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn both_grid_panes_load_their_thumbnails() {
    let dir = grid_fixture("gridsplit", 4);
    let other = grid_fixture("gridsplit-other", 3);
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.send(Msg::Activate(1, Box::new(Msg::Go(other.clone()))));
    h.send(Msg::Activate(1, Box::new(Msg::ToggleView)));
    h.send(Msg::Activate(0, Box::new(Msg::ToggleView)));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        h.settle();
        let app = h.app();
        let loaded: usize = app
            .tabs
            .iter()
            .map(|t| t.entries().filter(|e| app.thumbs.ready(&e.path).is_some()).count())
            .sum();
        if loaded == 7 {
            break;
        }
        assert!(Instant::now() < deadline, "only {loaded} thumbnails loaded");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}
