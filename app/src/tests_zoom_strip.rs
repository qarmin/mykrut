//! The zoom strokes and the order of the status bar.

use std::fs;

use zelazo::{app::Key, test::Harness};

use crate::{
    model::{FileManager, Msg},
    tests::{fixture, harness},
    zoom_strip::{ITEM_LEVELS, ROW_LEVELS, STEPS, STRIP, bar_key},
};

/// One wheel notch as zelazo reports it over a node that zooms by the plain wheel.
const NOTCH_UP: f32 = 1.071_773_5;

fn clean(h: &mut Harness<FileManager>) {
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
}

#[test]
fn a_click_on_a_bar_and_a_drag_along_the_bars_set_the_size() {
    let dir = fixture("zoom-click");
    let mut h = harness(&dir);
    for step in 0..STEPS {
        h.click(bar_key(step).as_str()).unwrap();
        assert_eq!(h.app().row_px, ROW_LEVELS[step]);
    }
    h.drag(bar_key(1).as_str(), bar_key(4).as_str()).unwrap();
    assert_eq!(h.app().row_px, ROW_LEVELS[4]);
    h.send(Msg::ToggleView);
    h.settle();
    h.click(bar_key(5).as_str()).unwrap();
    assert_eq!(h.app().item_size as f32, ITEM_LEVELS[5]);
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_wheel_over_the_strip_steps_a_level_per_notch_and_sums_the_parts_of_a_touchpad() {
    let dir = fixture("zoom-wheel");
    let mut h = harness(&dir);
    let rect = h.rect(STRIP).unwrap();
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    assert!(h.wheel_zooms_at(x, y));
    h.pinch(STRIP, NOTCH_UP).unwrap();
    assert_eq!(h.app().row_px, ROW_LEVELS[3]);
    h.pinch(STRIP, 1.0 / NOTCH_UP).unwrap();
    h.pinch(STRIP, 1.0 / NOTCH_UP).unwrap();
    assert_eq!(h.app().row_px, ROW_LEVELS[1]);
    for _ in 0..9 {
        h.pinch(STRIP, NOTCH_UP.powf(0.1)).unwrap();
    }
    assert_eq!(h.app().row_px, ROW_LEVELS[1]);
    h.pinch(STRIP, NOTCH_UP.powf(0.1)).unwrap();
    assert_eq!(h.app().row_px, ROW_LEVELS[2]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_focused_strip_takes_the_arrow_keys_home_and_end() {
    let dir = fixture("zoom-keys");
    let mut h = harness(&dir);
    h.focus(STRIP).unwrap();
    for (key, level) in [
        (Key::Right, 3),
        (Key::Up, 4),
        (Key::Left, 3),
        (Key::End, STEPS - 1),
        (Key::Home, 0),
    ] {
        h.key(key).unwrap();
        assert_eq!(h.app().row_px, ROW_LEVELS[level], "{key:?}");
    }
    assert!(h.app().tab().selected.is_empty());
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_status_line_stays_in_the_middle_and_a_long_one_is_cut_before_the_strokes() {
    let dir = fixture("status-order");
    let mut h = harness(&dir);
    let bar = h.rect("status-bar").unwrap();
    let (free, status, strip) = (
        h.rect("status-free").unwrap(),
        h.rect("status").unwrap(),
        h.rect(STRIP).unwrap(),
    );
    assert!(free.x < status.x && status.x < strip.x);
    let middle = (status.x + status.width / 2.0) - (bar.x + bar.width / 2.0);
    assert!(middle.abs() < 2.0, "{middle}");
    h.send(Msg::Finished(Err("a long message ".repeat(40))));
    h.settle();
    let status = h.rect("status").unwrap();
    assert!(status.x + status.width <= h.rect(STRIP).unwrap().x);
    assert!(status.x >= free.x + free.width);
    clean(&mut h);
    fs::remove_dir_all(&dir).unwrap();
}
