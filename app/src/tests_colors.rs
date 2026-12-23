//! The color of the selection marks what is selected and nothing that merely hangs in it.

use zelazo::test::Harness;

use crate::{
    model::FileManager,
    places::Place,
    screens,
    settings_ui::theme_for,
    tests::{harness, harness_with},
    tests_screens::sandbox,
};

const SELECTION_FILLS: [&str; 4] = [
    "selection",
    "surface-selected",
    "surface-selected-hover",
    "surface-selected-pressed",
];
/// The selected letters of a text field.
const FIELD_SELECTION: &str = "-selection";
/// The name of a selected item of the icon view, on a tile of a quieter color.
const GRID_CELL: &str = "-cell-";
const NAME: &str = "-name";

/// Nodes drawn in the color of the selection without being selected themselves.
fn falsely_marked(h: &mut Harness<FileManager>) -> Vec<String> {
    let theme = theme_for(h.app().look, h.app().dark_theme, 1.0);
    let marks = SELECTION_FILLS.map(|name| theme.color[name].to_string());
    h.tree_painted()
        .unwrap()
        .nodes
        .into_iter()
        .filter(|node| !node.state.selected && !node.key.as_str().ends_with(FIELD_SELECTION))
        .filter(|node| !(node.key.as_str().contains(GRID_CELL) && node.key.as_str().ends_with(NAME)))
        .filter(|node| {
            let fill = node.paint.as_ref().and_then(|paint| paint.fill.as_ref());
            fill.is_some_and(|fill| marks.contains(fill))
        })
        .map(|node| node.path)
        .collect()
}

#[test]
fn only_selected_things_have_the_color_of_the_selection_on_every_screen() {
    let (root, home) = sandbox("colors");
    let mut problems = Vec::new();
    for screen in screens::all() {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        let marked = falsely_marked(&mut h);
        if !marked.is_empty() {
            problems.push(format!("{}: {marked:?}", screen.id));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_current_folder_is_marked_alike_in_the_places_and_in_the_tree() {
    let (root, home) = sandbox("current-folder");
    let marks = |id: &str| -> Vec<Option<String>> {
        let screen = screens::all().find(|screen| screen.id == id).unwrap();
        let mut h = harness_with(&home, |app| {
            app.places = vec![Place {
                name: "Documents".to_owned(),
                path: home.join("Documents"),
                icon: "folder",
            }];
        });
        screen.show(&mut h, &home);
        h.tree_painted()
            .unwrap()
            .nodes
            .into_iter()
            .filter(|node| node.state.selected && node.path.contains(crate::places::PLACES_KEY))
            .map(|node| node.paint.and_then(|paint| paint.fill))
            .collect()
    };
    let (places, tree) = (marks(screens::id::LIST), marks(screens::id::SIDE_TREE));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(places.len(), 1, "{places:?}");
    assert_eq!(places, tree);
}

#[test]
fn a_selected_icon_has_a_quiet_tile_and_only_its_name_in_the_color_of_the_selection() {
    let (root, home) = sandbox("grid-selection");
    let mut h = harness(&home);
    screens::all()
        .find(|screen| screen.id == crate::screens_edit::id::CUT_GRID)
        .unwrap()
        .show(&mut h, &home);
    h.resize(1100, 700);
    h.settle();
    let theme = theme_for(h.app().look, h.app().dark_theme, 1.0);
    let selection = theme.color["surface-selected"].to_string();
    let nodes = h.tree_painted().unwrap().nodes;
    let fill = |key: &str| {
        let node = nodes.iter().find(|node| node.key.as_str() == key).unwrap();
        node.paint.as_ref().and_then(|paint| paint.fill.clone())
    };
    let selected = nodes
        .iter()
        .find(|node| node.state.selected && node.key.as_str().starts_with("t0-cell-"))
        .unwrap()
        .key
        .as_str()
        .to_owned();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(fill(&selected), Some(theme.color["tile-selected"].to_string()));
    assert_eq!(fill(&format!("{selected}{NAME}")), Some(selection));
    assert_eq!(fill(&format!("t0-cell-0{NAME}")), None);
}

#[test]
fn the_active_tab_has_the_fill_of_the_files_under_it_and_not_that_of_the_selection() {
    let (root, home) = sandbox("tab-fill");
    for (id, fill) in [("tabs", "bar"), ("tabs-grid", "row")] {
        let mut h = harness(&home);
        screens::all()
            .find(|screen| screen.id == id)
            .unwrap()
            .show(&mut h, &home);
        let theme = theme_for(h.app().look, h.app().dark_theme, 1.0);
        let nodes = h.tree_painted().unwrap().nodes;
        let active = format!("tab-{}", h.app().active);
        let tab = nodes.iter().find(|node| node.key.as_str() == active).unwrap();
        let painted = tab.paint.as_ref().and_then(|paint| paint.fill.clone());
        assert_eq!(painted, Some(theme.color[fill].to_string()), "{id}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
