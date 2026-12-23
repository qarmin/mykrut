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

/// Nodes drawn in the color of the selection without being selected themselves.
fn falsely_marked(h: &mut Harness<FileManager>) -> Vec<String> {
    let theme = theme_for(h.app().dark_theme, 1.0);
    let marks = SELECTION_FILLS.map(|name| theme.color[name].to_string());
    h.tree_painted()
        .unwrap()
        .nodes
        .into_iter()
        .filter(|node| !node.state.selected && !node.key.as_str().ends_with(FIELD_SELECTION))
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
            .filter(|node| node.state.selected && node.path.contains(crate::places::SIDEBAR_KEY))
            .map(|node| node.paint.and_then(|paint| paint.fill))
            .collect()
    };
    let (places, tree) = (marks(screens::id::LIST), marks(screens::id::SIDE_TREE));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(places.len(), 1, "{places:?}");
    assert_eq!(places, tree);
}
