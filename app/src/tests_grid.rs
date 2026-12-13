use std::{fs, path::Path};

use imagia::{ColorType, Image};
use zelazo::app::{Key, Modifiers};

use crate::{
    model::Msg,
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
};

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
    wait_for(&mut h, "6 thumbnails", |app| {
        app.tab()
            .entries()
            .filter(|e| app.thumbs.ready(&e.path).is_some())
            .count()
            == 6
    });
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
fn scrolling_the_grid_moves_the_range_the_thumbnails_follow() {
    let dir = grid_fixture("gridscroll", 200);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    h.tree().unwrap();
    h.settle();
    let first = h.app().tab().visible.clone();
    assert!(!first.is_empty() && first.start == 0, "{first:?}");
    h.scroll(crate::grid_view::grid_key(0).as_str(), 0.0, 4000.0).unwrap();
    h.tree().unwrap();
    h.settle();
    let later = h.app().tab().visible.clone();
    assert!(later.start > first.end, "{first:?} then {later:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn thumbnail_memory_is_kept_under_the_budget() {
    let dir = grid_fixture("budget", 12);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    let paths: Vec<_> = h.app().tab().entries().map(|e| e.path.clone()).collect();
    let mut thumbs = crate::thumbs::Thumbs::new(zelazo::raster::SharedAssets::new(), 1);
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
    wait_for(&mut h, "thumbnails", |a| {
        a.thumbs.in_flight() == 0 && a.thumbs.used_bytes() > 0
    });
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
    wait_for(&mut h, "7 thumbnails", |app| {
        let loaded: usize = app
            .tabs
            .iter()
            .map(|t| t.entries().filter(|e| app.thumbs.ready(&e.path).is_some()).count())
            .sum();
        loaded == 7
    });
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&other).unwrap();
}

#[test]
fn ctrl_wheel_zoom_resizes_grid_items_between_the_limits() {
    let dir = grid_fixture("pinch", 6);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    let before = h.app().item_size;
    h.pinch("t0-files-pane", 1.25).unwrap();
    h.settle();
    assert_eq!(h.app().item_size, (before as f32 * 1.25).round() as u32);
    h.pinch("t0-files-pane", 100.0).unwrap();
    assert_eq!(h.app().item_size, 256);
    h.pinch("t0-files-pane", 0.001).unwrap();
    assert_eq!(h.app().item_size, 64);
    h.send(Msg::ZoomReset);
    assert_eq!(h.app().item_size, crate::settings::DEFAULT_GRID_PX);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_wheel_zoom_resizes_list_rows_between_the_limits() {
    let dir = grid_fixture("row-pinch", 6);
    let mut h = harness(&dir);
    h.pinch("t0-files-pane", 1.25).unwrap();
    h.settle();
    assert_eq!(h.app().row_px, 35.0);
    h.pinch("t0-files-pane", 100.0).unwrap();
    assert_eq!(h.app().row_px, crate::view::ROW_HEIGHT_RANGE.1);
    h.pinch("t0-files-pane", 0.001).unwrap();
    assert_eq!(h.app().row_px, crate::view::ROW_HEIGHT_RANGE.0);
    h.send(Msg::ZoomReset);
    assert_eq!(h.app().row_px, crate::view::ROW_HEIGHT);
    assert_eq!(h.app().item_size, crate::settings::DEFAULT_GRID_PX);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}
