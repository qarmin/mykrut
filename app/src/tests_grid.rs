use std::{fs, path::Path};

use imagia::{ColorType, Image};
use zelazo::{
    app::{Key, Modifiers},
    test::Harness,
};

use crate::{
    dir_counts::Reach,
    model::{FileManager, Msg},
    tab::ViewMode,
    tests::{fixture, harness, wait_for},
    thumb_limit::ThumbLimit,
};

pub(crate) fn write_png(path: &Path, w: u32, h: u32, rgb: [u8; 3]) {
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
fn an_edited_picture_gets_a_new_thumbnail() {
    let dir = grid_fixture("grid-edited", 2);
    let mut h = harness(&dir);
    h.send(Msg::ToggleView);
    let edited = dir.join("img001.png");
    wait_for(&mut h, "the first thumbnail", |app| app.thumbs.ready(&edited).is_some());
    let wide = imagia::Image::from_u8(60, 20, imagia::ColorType::Rgb, vec![200; 60 * 20 * 3]).unwrap();
    fs::write(&edited, wide.to_png().unwrap()).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&edited)
        .unwrap()
        .set_modified(later)
        .unwrap();
    h.send(Msg::Refresh);
    wait_for(&mut h, "the thumbnail of the edited picture", |app| {
        app.thumbs.ready(&edited).is_some_and(|t| t.width == 3 * t.height)
    });
    assert_eq!(h.app().thumbs.in_flight(), 0);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn list_rows_show_thumbnails_in_place_of_icons_and_compact_view_keeps_icons() {
    let dir = grid_fixture("list-thumbs", 3);
    let mut h = harness(&dir);
    assert_eq!(h.app().tab().mode, ViewMode::List);
    h.send(Msg::ThumbTick);
    wait_for(&mut h, "3 thumbnails", |app| {
        app.tab()
            .entries()
            .filter(|e| app.thumbs.ready(&e.path).is_some())
            .count()
            == 3
    });
    let row = h.app().tab().entries().position(|e| e.name() == "img001.png").unwrap();
    let slot = h.rect(format!("t0-row-{row}-thumbslot").as_str()).unwrap();
    let picture = h.rect(format!("t0-row-{row}-thumb").as_str()).unwrap();
    assert!((slot.width - slot.height).abs() < 0.5, "{slot:?}");
    assert!(
        picture.width <= slot.width + 0.5 && picture.height < slot.height,
        "4:3 fits the square: {picture:?}"
    );
    h.rect(format!("t0-row-{row}-icon").as_str()).unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::SetViewMode(ViewMode::Compact));
    h.settle();
    h.rect("t0-cell-0-thumb").unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn thumbnails_set_to_never_leave_the_icons_and_all_brings_them_back() {
    let dir = grid_fixture("grid-reach", 3);
    let mut h = harness(&dir);
    h.send(Msg::SetThumbnails(Reach::Never));
    h.send(Msg::ToggleView);
    h.settle();
    assert_eq!(h.app().thumbs.in_flight(), 0);
    assert_eq!(h.app().thumbs.used_bytes(), 0);
    h.rect("t0-cell-0-thumb").unwrap_err();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::OpenSettings);
    h.click("set-pages-tab-2").unwrap();
    h.click("set-thumbnails-1").unwrap();
    assert_eq!(h.app().thumbs.reach, Reach::All);
    h.send(Msg::CloseSettings);
    wait_for(&mut h, "3 thumbnails", |app| {
        app.tab()
            .entries()
            .filter(|e| app.thumbs.ready(&e.path).is_some())
            .count()
            == 3
    });
    h.send(Msg::SetThumbnails(Reach::LocalOnly));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn files_above_the_size_limit_keep_their_icons_until_any_size_is_chosen() {
    let dir = grid_fixture("grid-limit", 2);
    let big = dir.join("img001.png");
    // trailing zeros after the end of a PNG are ignored, so the big file still has a picture
    fs::File::options()
        .write(true)
        .open(&big)
        .unwrap()
        .set_len(10_000_001)
        .unwrap();
    let mut h = harness(&dir);
    h.send(Msg::OpenSettings);
    h.click("set-pages-tab-2").unwrap();
    h.click("set-thumb-limit-1").unwrap();
    assert_eq!(h.app().thumbs.limit, ThumbLimit::Mb10);
    assert_eq!(crate::settings::load().thumbnail_limit, ThumbLimit::Mb10.index());
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.send(Msg::CloseSettings);
    h.send(Msg::ToggleView);
    wait_for(&mut h, "the small picture", |app| {
        app.thumbs.ready(&dir.join("img000.png")).is_some() && app.thumbs.in_flight() == 0
    });
    assert!(h.app().thumbs.ready(&big).is_none());
    h.send(Msg::SetThumbLimit(ThumbLimit::Unlimited));
    wait_for(&mut h, "the big picture", |app| app.thumbs.ready(&big).is_some());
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
fn the_compact_view_draws_icons_in_columns_moves_by_columns_and_toggles_back_to_the_list() {
    let dir = grid_fixture("compact", 30);
    let mut h = harness(&dir);
    h.send(Msg::SetViewMode(ViewMode::Compact));
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let first = h.rect("t0-cell-0").unwrap();
    let second = h.rect("t0-cell-1").unwrap();
    assert_eq!(first.width, crate::grid_view::COMPACT_WIDTH);
    assert!(first.height < 40.0 && second.x > first.x && (second.y - first.y).abs() < 1.0);
    h.rect("t0-cell-0-icon").unwrap();
    assert_eq!(h.app().thumbs.in_flight(), 0, "no thumbnails for small icons");
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().tab().cursor, Some(1));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert!(
        h.app().tab().cursor.unwrap() >= 3,
        "a line down is a whole row of columns"
    );
    let saved = crate::settings::load().folder_views;
    assert_eq!(saved.get(&dir.display().to_string()), Some(&ViewMode::Compact.index()));
    h.send(Msg::ToggleView);
    assert_eq!(h.app().tab().mode, ViewMode::List);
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
        origin: (0.0, 0.0),
        on_item: false,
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

#[test]
fn many_small_zoom_steps_add_up() {
    let dir = grid_fixture("small-steps", 6);
    let mut h = harness(&dir);
    for _ in 0..20 {
        h.pinch("t0-files-pane", 1.01).unwrap();
    }
    assert!(h.app().row_px > 33.0, "{}", h.app().row_px);
    h.send(Msg::ToggleView);
    h.settle();
    let before = h.app().item_size;
    for _ in 0..20 {
        h.pinch("t0-files-pane", 1.002).unwrap();
    }
    assert!(h.app().item_size > before, "{}", h.app().item_size);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_toolbar_button_shows_its_tooltip_after_a_rest() {
    let dir = grid_fixture("tooltip", 2);
    let mut h = harness(&dir);
    h.hover("back").unwrap();
    h.advance(zelazo::widgets::TOOLTIP_DELAY_MS + 50);
    h.settle();
    h.rect("back-tooltip").unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn zooming_the_list_scales_only_the_list_text() {
    let dir = grid_fixture("list-text", 3);
    let mut h = harness(&dir);
    let before = h.rect("t0-row-0-name").unwrap().height;
    let toolbar_before = h.rect("back").unwrap().height;
    h.send(Msg::SetZoom(56.0));
    h.settle();
    assert!(h.rect("t0-row-0-name").unwrap().height > before);
    assert_eq!(h.rect("back").unwrap().height, toolbar_before);
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_grid_caption_chosen_in_the_settings_shows_under_each_name_and_makes_the_cells_taller() {
    let dir = fixture("grid-caption");
    fs::write(dir.join("sub/one"), b"").unwrap();
    let mut h = harness(&dir);
    h.send(Msg::SetViewMode(ViewMode::Grid));
    h.settle();
    let index = |h: &zelazo::test::Harness<crate::model::FileManager>, name: &str| {
        h.app().tab().entries().position(|e| e.name() == name).unwrap()
    };
    let (sub, file) = (index(&h, "sub"), index(&h, "a.txt"));
    let plain = h.rect(format!("t0-cell-{file}").as_str()).unwrap();
    h.rect(format!("t0-cell-{file}-caption").as_str()).unwrap_err();

    h.send(Msg::OpenSettings);
    h.click("set-pages-tab-1").unwrap();
    h.click("set-grid-caption-trigger").unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    h.click("set-grid-caption-option-1").unwrap();
    assert!(!h.app().caption_menu, "picking closes the list");
    assert_eq!(h.app().behavior.grid_caption, crate::grid_caption::GridCaption::Size);
    h.send(Msg::CloseSettings);
    wait_for(&mut h, "folder counts", |app| app.counts_pending() == 0);
    h.settle();
    assert_eq!(
        h.text(format!("t0-cell-{sub}-caption").as_str()).as_deref(),
        Some("1 item")
    );
    assert_eq!(
        h.text(format!("t0-cell-{file}-caption").as_str()).as_deref(),
        Some("5 B")
    );
    let taller = h.rect(format!("t0-cell-{file}").as_str()).unwrap();
    assert!(taller.height > plain.height, "{taller:?} vs {plain:?}");
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

    h.send(Msg::SetGridCaption(crate::grid_caption::GridCaption::Permissions));
    h.settle();
    let entry = h.app().tab().entries().nth(file).unwrap().clone();
    let permissions = h.app().cell_text(crate::columns::Column::Permissions, &entry);
    assert!(!permissions.is_empty());
    assert_eq!(h.text(format!("t0-cell-{file}-caption").as_str()), Some(permissions));

    h.send(Msg::SetViewMode(ViewMode::Compact));
    h.settle();
    h.rect(format!("t0-cell-{file}-caption").as_str()).unwrap_err();
    h.send(Msg::SetGridCaption(crate::grid_caption::GridCaption::Nothing));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_name_cut_in_its_cell_or_row_shows_whole_under_the_resting_pointer() {
    let dir = fixture("full-name");
    let whole = format!("{}.txt", "summer holidays ".repeat(9));
    fs::write(dir.join(&whole), "x").unwrap();
    let mut h = harness(&dir);
    let rest_on = |h: &mut zelazo::test::Harness<crate::model::FileManager>, key: &str| {
        h.hover(key).unwrap();
        h.advance(zelazo::widgets::TOOLTIP_DELAY_MS + 50);
        h.settle();
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.text(format!("{key}-full-text").as_str())
    };
    let at = |name: &str| h.app().tab().entries().position(|e| e.name() == name).unwrap();
    let (short, long) = (at("a.txt"), at(&whole));
    for (mode, item) in [
        (ViewMode::Grid, "cell"),
        (ViewMode::Compact, "cell"),
        (ViewMode::List, "row"),
    ] {
        h.send(Msg::SetViewMode(mode));
        h.settle();
        assert_eq!(rest_on(&mut h, &format!("t0-{item}-{short}")), None, "{mode:?}");
        assert_eq!(
            rest_on(&mut h, &format!("t0-{item}-{long}")).as_deref(),
            Some(whole.as_str()),
            "{mode:?}"
        );
    }
    h.send(Msg::OpenMenu(200.0, 200.0, Some(long)));
    h.settle();
    h.rect(format!("t0-row-{long}-full").as_str()).unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_name_that_just_fits_shows_no_bubble_whatever_its_letters() {
    let dir = fixture("full-name-letters");
    // narrower and wider than an average letter, a word that breaks and many short ones
    let names = [
        "l".repeat(24),
        "W".repeat(9),
        "W".repeat(40),
        "a b c d e f g h i".to_owned(),
    ];
    for name in &names {
        fs::write(dir.join(name), "x").unwrap();
    }
    let mut h = harness(&dir);
    for mode in [ViewMode::Grid, ViewMode::Compact, ViewMode::List] {
        h.send(Msg::SetViewMode(mode));
        h.settle();
        let item = if mode == ViewMode::List { "row" } else { "cell" };
        for (name, cut) in names.iter().zip([false, false, true, false]) {
            let index = h.app().tab().entries().position(|e| e.name() == name).unwrap();
            let key = format!("t0-{item}-{index}");
            h.hover(key.as_str()).unwrap();
            h.advance(zelazo::widgets::TOOLTIP_DELAY_MS + 50);
            h.settle();
            // the width of a name is known after the next layout
            assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
            let shown = h.text(format!("{key}-full-text").as_str()).is_some();
            assert_eq!(shown, cut, "{mode:?} {name}");
        }
    }
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn zooming_keeps_what_was_looked_at_in_sight() {
    let dir = grid_fixture("zoom-place", 400);
    let mut h = harness(&dir);
    for (list, item) in [("files-0", "row"), ("grid-0", "cell")] {
        h.scroll(list, 0.0, 3000.0).unwrap();
        h.settle();
        let cell = format!("t0-{item}-{}", middle_item(&mut h, item));
        h.click(cell.as_str()).unwrap();
        // the header of the list grows with its text, so the pane is what the place is measured from
        let middle = |h: &mut Harness<FileManager>| {
            let item = h.rect(cell.as_str()).unwrap();
            item.y + item.height / 2.0 - h.rect(list).unwrap().y
        };
        let before = middle(&mut h);
        for step in [6, 0, 4, 2] {
            h.click(crate::zoom_strip::bar_key(step).as_str()).unwrap();
            h.settle();
            let now = middle(&mut h);
            assert!((now - before).abs() < 2.0, "{cell} at {now}, was {before}");
        }
        h.scroll(list, 0.0, 900.0).unwrap();
        h.settle();
        let first = h.app().tab().visible.start;
        h.resize(1100, 640);
        h.settle();
        assert_eq!(
            h.app().tab().visible.start,
            first,
            "a scrolled list stays when the window is resized"
        );
        h.resize(1100, 700);
        h.settle();
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        h.send(Msg::ToggleView);
        h.settle();
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// The number of the item of the pane nearest to the middle of the window.
fn middle_item(h: &mut Harness<FileManager>, item: &str) -> usize {
    let distance = |n: usize| {
        let rect = h.rect(format!("t0-{item}-{n}").as_str()).ok()?;
        Some((n, (rect.y + rect.height / 2.0 - 350.0).abs()))
    };
    (0..400)
        .filter_map(distance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
        .unwrap()
}
