use std::fs;

use zelazo::test::Selector;

use crate::{
    model::Msg,
    scroll_goal::ScrollGoal,
    tests::{fixture, harness},
};

/// From the left edge of a list row to the empty part of its name column.
const BESIDE_NAME: f32 = 200.0;

fn many(name: &str, n: usize) -> std::path::PathBuf {
    let dir = fixture(name);
    for i in 0..n {
        fs::write(dir.join(format!("f{i:02}.txt")), b"x").unwrap();
    }
    dir
}

fn names(h: &zelazo::test::Harness<crate::model::FileManager>) -> Vec<String> {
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
    h.press_down(Selector::Point(from.x + BESIDE_NAME, from.y + 5.0))
        .unwrap();
    h.drag_to(to.x + BESIDE_NAME, to.y + 5.0).unwrap();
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
        modifiers: zelazo::app::Modifiers::CTRL,
        clicks: 1,
        origin: (0.0, 0.0),
        on_item: false,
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
    h.hover(Selector::Point(1.0, 1.0)).unwrap();
    h.settle();
    let (first, second) = (h.rect("t0-cell-0").unwrap(), h.rect("t0-cell-1").unwrap());
    let gap = ((first.x + first.width + second.x) / 2.0, first.y + 20.0);
    assert!(
        second.x - (first.x + first.width) > 1.0,
        "the cells leave a gap between them"
    );
    h.assert_no_visual_change(|h| {
        h.hover(Selector::Point(gap.0, gap.1)).unwrap();
        h.settle();
    });
}

#[test]
fn a_click_in_the_gap_between_cells_clears_the_selection_and_cells_keep_their_width() {
    let dir = many("gap-click", 12);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    h.settle();
    h.click("t0-cell-0").unwrap();
    h.settle();
    assert_eq!(h.app().tab().selected.len(), 1);
    let (first, second) = (h.rect("t0-cell-0").unwrap(), h.rect("t0-cell-1").unwrap());
    assert!((first.width - second.width).abs() < 0.01);
    h.click(Selector::Point(
        (first.x + first.width + second.x) / 2.0,
        first.y + 20.0,
    ))
    .unwrap();
    h.settle();
    assert!(h.app().tab().selected.is_empty());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_selected_row_onto_the_other_pane_moves_it_there() {
    let dir = many("drag-files", 3);
    let dest = dir.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.send(Msg::Activate(1, Box::new(Msg::Go(dest.clone()))));
    h.send(Msg::SelectTab(0));
    h.settle();
    let row = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "f01.txt"))
        .unwrap();
    let key = format!("t0-row-{row}");
    h.click(key.as_str()).unwrap();
    h.settle();
    h.drag(key.as_str(), "t1-files-pane").unwrap();
    crate::tests::wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dest.join("f01.txt").exists()
    });
    assert!(!dir.join("f01.txt").exists(), "same device: moved");
    assert!(dir.join("f00.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_an_unselected_row_beside_its_name_draws_a_band() {
    let dir = many("drag-band", 6);
    let mut h = harness(&dir);
    h.send(Msg::ToggleSplit);
    h.settle();
    let from = h.rect("t0-row-1").unwrap();
    let to = h.rect("t0-row-3").unwrap();
    h.press_down(Selector::Point(from.x + BESIDE_NAME, from.y + 5.0))
        .unwrap();
    h.drag_to(to.x + BESIDE_NAME, to.y + 5.0).unwrap();
    h.settle();
    assert_eq!(names(&h).len(), 3);
    assert!(h.app().transfers.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_a_selected_row_onto_a_folder_moves_it_inside() {
    let dir = many("drag-folder", 3);
    let dest = dir.join("aaa-dest");
    fs::create_dir_all(&dest).unwrap();
    let mut h = harness(&dir);
    h.settle();
    let row_of = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        (0..h.app().tab().len())
            .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == name))
            .unwrap()
    };
    let (file, folder) = (row_of(&h, "f01.txt"), row_of(&h, "aaa-dest"));
    h.click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    h.drag(format!("t0-row-{file}").as_str(), format!("t0-row-{folder}").as_str())
        .unwrap();
    crate::tests::wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dest.join("f01.txt").exists()
    });
    assert!(!dir.join("f01.txt").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragging_selected_rows_says_what_is_being_dragged() {
    let dir = many("drag-note", 3);
    let mut h = harness(&dir);
    h.settle();
    h.click("t0-row-1").unwrap();
    h.settle();
    let from = h.rect("t0-row-1").unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(from.x + 60.0, from.y + 60.0).unwrap();
    h.settle();
    assert!(h.app().status().contains("Dragging 1 item"), "{}", h.app().status());
    assert!(
        h.rect("drag-ghost").is_ok_and(|r| r.x > from.x),
        "the ghost follows the pointer"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.release("t0-row-1").unwrap();
    h.settle();
    assert!(!h.app().status().contains("Dragging"), "{}", h.app().status());
    h.rect("drag-ghost").unwrap_err();
    let counts = h.app().tab().status();
    assert!(
        h.app().status().contains(&counts),
        "a note after the drag stands beside the counts"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_under_dragged_files_is_marked_as_the_target_until_they_leave_or_land() {
    let dir = many("drag-target", 3);
    fs::create_dir_all(dir.join("aaa-dest")).unwrap();
    let mut h = harness(&dir);
    h.settle();
    let folder = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "aaa-dest"))
        .unwrap();
    let file = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "f01.txt"))
        .unwrap();
    h.click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    let from = h.rect(format!("t0-row-{file}").as_str()).unwrap();
    let onto = h.rect(format!("t0-row-{folder}").as_str()).unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(onto.x + 40.0, onto.y + 5.0).unwrap();
    h.settle();
    assert_eq!(h.app().drop_target, Some((0, folder)));
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.drag_to(from.x + 40.0, from.y + 5.0).unwrap();
    h.settle();
    assert_eq!(h.app().drop_target, None);
    h.drag_to(onto.x + 40.0, onto.y + 5.0).unwrap();
    h.release(Selector::Point(onto.x + 40.0, onto.y + 5.0)).unwrap();
    h.settle();
    assert_eq!(h.app().drop_target, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_outline_of_a_band_goes_away_when_the_button_is_released() {
    let dir = many("band-release", 3);
    let mut h = harness(&dir);
    h.settle();
    let last = h.rect("t0-row-3").unwrap();
    let first = h.rect("t0-row-1").unwrap();
    h.press_down(Selector::Point(last.x + 100.0, last.y + 200.0)).unwrap();
    h.drag_to(first.x + 100.0, first.y + 5.0).unwrap();
    h.settle();
    h.rect("band").unwrap();
    h.release(Selector::Point(first.x + 100.0, first.y + 5.0)).unwrap();
    h.settle();
    h.rect("band").unwrap_err();
    assert!(h.app().band.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_outline_of_a_band_that_began_on_a_row_goes_away_when_the_button_is_released() {
    let dir = many("band-release-row", 20);
    let mut h = harness(&dir);
    h.settle();
    let from = h.rect("t0-row-2").unwrap();
    let to = h.rect("t0-row-5").unwrap();
    h.press_down(Selector::Point(from.x + BESIDE_NAME, from.y + 5.0))
        .unwrap();
    h.drag_to(to.x + BESIDE_NAME, to.y + 5.0).unwrap();
    h.settle();
    h.release(Selector::Point(to.x + BESIDE_NAME, to.y + 5.0)).unwrap();
    h.settle();
    assert!(h.app().band.is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_dragged_onto_another_tab_go_to_its_folder() {
    let dir = many("drag-tab", 3);
    let dest = dir.join("dest");
    fs::create_dir_all(&dest).unwrap();
    let mut h = harness(&dir);
    h.send(Msg::NewTab);
    h.send(Msg::Go(dest.clone()));
    h.send(Msg::SelectTab(0));
    h.settle();
    let file = (0..h.app().tab().len())
        .find(|&i| h.app().tab().entry(i).is_some_and(|e| e.name() == "f01.txt"))
        .unwrap();
    h.click(format!("t0-row-{file}").as_str()).unwrap();
    h.settle();
    let from = h.rect(format!("t0-row-{file}").as_str()).unwrap();
    let tab = h.rect("tab-1").unwrap();
    let onto = (tab.x + tab.width / 2.0, tab.y + tab.height / 2.0);
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(onto.0, onto.1).unwrap();
    h.settle();
    assert_eq!(h.app().drop_tab, Some(1));
    h.release(Selector::Point(onto.0, onto.1)).unwrap();
    crate::tests::wait_for(&mut h, "move", |app| {
        app.transfers.is_empty() && dest.join("f01.txt").exists()
    });
    assert!(!dir.join("f01.txt").exists());
    assert_eq!(h.app().drop_tab, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_band_held_below_the_list_scrolls_it_and_keeps_selecting() {
    let dir = many("band-edge", 60);
    let mut h = harness(&dir);
    let from = h.rect("t0-row-2").unwrap();
    let list = h.rect("files-0").unwrap();
    h.press_down(Selector::Point(from.x + BESIDE_NAME, from.y + 5.0))
        .unwrap();
    h.drag_to(from.x + BESIDE_NAME, list.y + list.height + 40.0).unwrap();
    let before = h.app().tab().selected.len();
    h.advance(3_000);
    h.settle();
    let after = h.app().tab().selected.len();
    assert!(
        after > before,
        "selection grew from {before} to {after} as the list scrolled"
    );
    assert_ne!(h.app().tab().scroll_goal, ScrollGoal::Cursor);
    let last = h.app().tab().len() - 1;
    assert!(
        h.app().tab().cursor == Some(last),
        "held long enough the band reaches the last row, cursor {:?}",
        h.app().tab().cursor
    );
    let released = h
        .release(Selector::Point(from.x + BESIDE_NAME, list.y + list.height + 40.0))
        .unwrap();
    h.settle();
    assert!(h.app().band.is_none(), "{released:?}");
    assert_eq!(h.app().tab().scroll_goal, ScrollGoal::Cursor);
    assert!(h.app().tab().selected.len() >= after);
    let ticks_after_release = h.advance(1_000);
    assert!(
        ticks_after_release <= 1,
        "the ticks stop once the band ends: {ticks_after_release}"
    );
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dragged_files_held_below_the_list_scroll_it_and_still_land_on_release() {
    let dir = many("drag-edge", 60);
    fs::create_dir(dir.join("zz-folder")).unwrap();
    let mut h = harness(&dir);
    h.click("t0-row-2").unwrap();
    let from = h.rect("t0-row-2").unwrap();
    let list = h.rect("files-0").unwrap();
    h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0)).unwrap();
    h.drag_to(from.x + 40.0, list.y + list.height + 10.0).unwrap();
    assert!(h.app().drag_files);
    h.advance(3_000);
    h.settle();
    assert!(
        h.app().tab().scroll_goal != ScrollGoal::Cursor,
        "the list scrolled under the dragged files"
    );
    assert_eq!(h.app().tab().selected.len(), 1, "dragging files selects nothing new");
    h.release(Selector::Point(from.x + 40.0, list.y + list.height + 10.0))
        .unwrap();
    h.settle();
    assert!(
        !h.app().drag_files,
        "the release ended the drag although the pressed row scrolled away"
    );
    assert_eq!(h.app().tab().scroll_goal, ScrollGoal::Cursor);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unselected_item_is_dragged_by_its_name_or_icon_in_every_view() {
    use crate::tab::ViewMode;
    for (mode, node, grips) in [
        (ViewMode::List, "row", [(16.0, 10.0), (45.0, 10.0)]),
        (ViewMode::Compact, "cell", [(12.0, 10.0), (45.0, 10.0)]),
        (ViewMode::Grid, "cell", [(0.5, 0.5), (0.5, 0.8)]),
    ] {
        for (n, grip) in grips.into_iter().enumerate() {
            let dir = many("drag-by-name", 4);
            let dest = dir.join("aaa-dest");
            fs::create_dir_all(&dest).unwrap();
            let mut h = harness(&dir);
            h.send(Msg::SetViewMode(mode));
            h.settle();
            let key = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
                let index = h.app().tab().entries().position(|e| e.name() == name).unwrap();
                format!("t0-{node}-{index}")
            };
            let [selected, dragged, folder] = ["f00.txt", "f02.txt", "aaa-dest"].map(|name| key(&h, name));
            h.click(selected.as_str()).unwrap();
            h.settle();
            let (from, onto) = (h.rect(dragged.as_str()).unwrap(), h.rect(folder.as_str()).unwrap());
            let grip = if mode == ViewMode::Grid {
                (grip.0 * from.width, grip.1 * from.height)
            } else {
                grip
            };
            h.press_down(Selector::Point(from.x + grip.0, from.y + grip.1)).unwrap();
            let target = (onto.x + onto.width / 2.0, onto.y + onto.height / 2.0);
            h.drag_to(target.0, target.1).unwrap();
            h.settle();
            assert!(h.app().band.is_none(), "{mode:?} {n}");
            h.release(Selector::Point(target.0, target.1)).unwrap();
            crate::tests::wait_for(&mut h, "move", |app| {
                app.transfers.is_empty() && dest.join("f02.txt").exists()
            });
            assert!(
                dir.join("f00.txt").exists(),
                "{mode:?} {n}: what was selected before stays"
            );
            assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
