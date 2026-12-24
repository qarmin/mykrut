//! The films click through the whole application (`docs/FILMS.md`): a control no script uses is missing from them.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const CONTROLS: [&str; 7] = [
    "Button",
    "Checkbox",
    "ComboBox",
    "RadioButton",
    "Slider",
    "Tab",
    "TextInput",
];
const AIMED: [&str; 3] = ["target", "from", "to"];

/// Controls no film can show, each with the reason. `N` stands for any number.
const LEFT_OUT: [(&str, &str); 20] = [
    ("archive-N-cancel", "an archive of the mock home is written at once"),
    ("bookmark-new-drop", "there only while files are dragged"),
    ("chooser-accept", "ends the application"),
    ("chooser-cancel", "ends the application"),
    ("crumb-more", "only in a narrow window"),
    ("details-open", "starts another program"),
    ("preview-open", "starts another program"),
    ("ow-run", "starts another program"),
    ("script-open", "starts another program"),
    ("script-terminal", "starts another program"),
    ("tN-placeholder-root", "starts another program"),
    ("history-N-show", "off for the made up transfers of the screen"),
    (
        "network-connect",
        "the dialog behind it is in the film from the sidebar",
    ),
    ("props-sum", "a field to copy from, nothing to do in it"),
    ("status-delete-cancel", "files of the mock home are deleted at once"),
    (
        crate::remote::STOP_CONNECTING,
        "the made up service of the mock mode answers at once",
    ),
    ("window-frame-close", "the window of a film has no frame"),
    ("window-frame-maximize", "the window of a film has no frame"),
    ("window-frame-minimize", "the window of a film has no frame"),
    ("zoom", "its steps are pressed one by one"),
];

fn below(path: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}

/// `t0-row-12` and `t1-row-3` are the same control: every number becomes `N`.
fn family(key: &str) -> String {
    let mut family = String::new();
    let mut in_number = false;
    for letter in key.chars() {
        if !letter.is_ascii_digit() {
            family.push(letter);
        } else if !in_number {
            family.push('N');
        }
        in_number = letter.is_ascii_digit();
    }
    family
}

fn used_by_the_films() -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for script in below("films") {
        let script: toml::Table = toml::from_str(&fs::read_to_string(script).unwrap()).unwrap();
        for step in script["step"].as_array().unwrap() {
            used.extend(AIMED.iter().filter_map(|field| step.get(field)?.as_str()).map(family));
        }
    }
    used
}

/// Every control of the golden trees, which are of every screen, with one that shows it.
fn controls() -> BTreeMap<String, String> {
    let mut controls = BTreeMap::new();
    for tree in below("tests/golden") {
        let screen = tree.file_stem().unwrap().to_string_lossy().into_owned();
        for line in fs::read_to_string(&tree).unwrap().lines() {
            let mut words = line.split_whitespace();
            if let (Some(key), Some(role)) = (words.next(), words.next())
                && CONTROLS.contains(&role)
            {
                controls.insert(family(key), screen.clone());
            }
        }
    }
    controls
}

#[test]
fn every_control_of_every_screen_is_used_in_a_film() {
    let used = used_by_the_films();
    let left_out: BTreeSet<&str> = LEFT_OUT.iter().map(|(family, _)| *family).collect();
    let controls = controls();
    let missing: Vec<_> = controls
        .iter()
        .filter(|(control, _)| !used.contains(*control) && !left_out.contains(control.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "add a step to app/films for (control, screen): {missing:#?}"
    );
    let stale: Vec<_> = left_out
        .iter()
        .filter(|control| used.contains(**control) || !controls.contains_key(**control))
        .collect();
    assert!(stale.is_empty(), "these need no exception any more: {stale:?}");
}
