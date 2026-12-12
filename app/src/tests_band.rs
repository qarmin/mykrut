use std::fs;

use zelazo_test::Selector;

use crate::model::Msg;
use crate::tests::{fixture, harness};

fn many(name: &str, n: usize) -> std::path::PathBuf {
    let dir = fixture(name);
    for i in 0..n {
        fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
    }
    dir
}

fn names(h: &zelazo_test::Harness<crate::model::FileManager>) -> Vec<String> {
    let app = h.app();
    let mut v: Vec<String> = app
        .tab()
        .entries()
        .filter(|e| app.tab().selected.contains(&e.path))
        .map(|e| e.name().to_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn dragging_over_rows_selects_the_rows_in_between() {
    let dir = many("band-list", 20);
    let mut h = harness(&dir);
    h.settle();
    let from = h.rect("t0-row-2").unwrap();
    let to = h.rect("t0-row-5").unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(to.x + 40.0, to.y + 5.0).unwrap();
    h.settle();
    let selected = names(&h);
    assert_eq!(selected.len(), 4, "{selected:?}");
    h.save_png(std::path::Path::new("../tmp/band_list.png")).unwrap();
}

#[test]
fn dragging_from_the_empty_area_below_the_rows_selects_upwards() {
    let dir = many("band-empty", 3);
    let mut h = harness(&dir);
    h.settle();
    let last = h.rect("t0-row-3").unwrap();
    let first = h.rect("t0-row-1").unwrap();
    h.press_down(Selector::Point(last.x + 100.0, last.y + 200.0)).unwrap();
    h.drag_to(first.x + 100.0, first.y + 5.0).unwrap();
    h.settle();
    assert_eq!(names(&h), ["a.txt", "f00.txt", "f01.txt", "f02.txt"]);
}

#[test]
fn ctrl_drag_keeps_the_earlier_selection() {
    let dir = many("band-ctrl", 20);
    let mut h = harness(&dir);
    h.settle();
    h.send(Msg::SelectAll);
    h.send(Msg::RowDown {
        row: 0,
        modifiers: zelazo_app::Modifiers::CTRL,
        clicks: 1,
    });
    h.settle();
    assert_eq!(h.app().tab().selected.len(), 21);
}

#[test]
fn dragging_across_grid_cells_selects_a_block_and_draws_the_outline() {
    let dir = many("band-grid", 30);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    let a = h.rect("t0-cell-1").unwrap();
    let b = h.rect("t0-cell-6").unwrap();
    h.press_down(Selector::Point(a.x + 20.0, a.y + 20.0)).unwrap();
    h.drag_to(b.x + 20.0, b.y + 20.0).unwrap();
    h.settle();
    let selected = names(&h);
    assert!(selected.len() >= 4, "{selected:?}");
    assert!(h.rect("band").is_ok(), "the band outline is drawn");
    h.save_png(std::path::Path::new("../tmp/band_grid.png")).unwrap();
}

#[test]
fn the_empty_area_of_the_grid_does_not_light_up_under_the_pointer() {
    let dir = many("hover-grid", 40);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    h.hover(Selector::Point(5.0, 5.0)).unwrap();
    h.settle();
    let before = h.frame().unwrap().clone();
    h.hover(Selector::Point(880.0, 300.0)).unwrap();
    h.settle();
    assert_eq!(&before, h.frame().unwrap(), "hovering the empty area must not repaint anything");
}
