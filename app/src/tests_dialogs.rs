//! Dialogs stay inside the window with their title and buttons in sight, however low it is.

use zelazo::{
    app::{Key, Modifiers},
    ir::Role,
    layout::Rect,
    test::Harness,
};

use crate::{
    dialog_fit::WINDOW_MARGIN,
    dialogs::NAME_FIELD,
    model::{FileManager, Msg},
    screens,
    settings_ui::SettingsPage,
    tests::{fixture, harness, wait_for},
    tests_screens::sandbox,
};

const WINDOWS: [(u32, u32); 4] = [(1100, 700), (900, 450), (760, 380), (620, 600)];
const TOLERANCE: f32 = 0.51;
/// A bar for less than this hides nothing worth scrolling to.
const LEAST_SCROLL: f32 = 12.0;

fn dialog_keys(h: &mut Harness<FileManager>) -> Vec<String> {
    h.tree()
        .unwrap()
        .nodes
        .into_iter()
        .filter(|node| node.role == Role::Dialog)
        .map(|node| node.key.as_str().to_owned())
        .collect()
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x - TOLERANCE
        && inner.y >= outer.y - TOLERANCE
        && inner.x + inner.width <= outer.x + outer.width + TOLERANCE
        && inner.y + inner.height <= outer.y + outer.height + TOLERANCE
}

/// The title and the row of buttons, the first and the last thing of a dialog.
fn ends(h: &mut Harness<FileManager>, dialog: &str) -> Vec<String> {
    let nodes = h.tree().unwrap().nodes;
    let parent = nodes.iter().find(|node| node.key.as_str() == dialog).unwrap();
    let children: Vec<&str> = nodes
        .iter()
        .filter(|node| {
            node.path
                .strip_prefix(&parent.path)
                .is_some_and(|rest| rest.matches('/').count() == 1)
        })
        .map(|node| node.key.as_str())
        .collect();
    [children.first(), children.last()]
        .into_iter()
        .flatten()
        .map(|key| (*key).to_owned())
        .collect()
}

/// What of a dialog scrolls by less than a line: in a dialog that could be higher its content is meant to fit, and a
/// bar as long as the content stands beside it for nothing.
fn short_scrolls(h: &mut Harness<FileManager>, dialog: &str) -> Vec<(String, f32)> {
    let path = format!("/{dialog}/");
    let inside: Vec<String> = h
        .tree()
        .unwrap()
        .nodes
        .into_iter()
        .filter(|node| node.path.contains(&path))
        .map(|node| node.key.as_str().to_owned())
        .collect();
    h.layout()
        .unwrap()
        .nodes()
        .iter()
        .filter(|node| node.shows_scroll_bar() && inside.iter().any(|key| key == node.key.as_str()))
        .map(|node| (node.key.as_str().to_owned(), node.scroll_range().height))
        .filter(|(_, hidden)| *hidden < LEAST_SCROLL)
        .collect()
}

#[test]
fn every_dialog_fits_a_low_window_with_its_title_and_buttons() {
    let (root, home) = sandbox("dialogs-fit");
    let mut problems = Vec::new();
    let mut seen = 0;
    for screen in screens::all() {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        for (width, height) in WINDOWS {
            h.resize(width, height);
            h.settle();
            let window = Rect {
                x: 0.0,
                y: 0.0,
                width: width as f32,
                height: height as f32,
            };
            for dialog in dialog_keys(&mut h) {
                seen += 1;
                let card = h.rect(dialog.as_str()).unwrap();
                if !inside(card, window) {
                    problems.push(format!("{} {width}x{height}: {card:?}", screen.id));
                }
                for part in ends(&mut h, &dialog) {
                    let rect = h.rect(part.as_str()).unwrap();
                    if !inside(rect, card) {
                        problems.push(format!("{} {width}x{height}: {part} {rect:?} in {card:?}", screen.id));
                    }
                }
                let has_room = card.height + 2.0 * WINDOW_MARGIN + TOLERANCE < window.height;
                for (key, hidden) in short_scrolls(&mut h, &dialog).into_iter().filter(|_| has_room) {
                    problems.push(format!(
                        "{} {width}x{height}: {key} scrolls by only {hidden} px",
                        screen.id
                    ));
                }
                let found = h.diagnostics().unwrap();
                if !found.is_empty() {
                    problems.push(format!("{} {width}x{height}: {found:?}", screen.id));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(seen > 100, "only {seen} dialogs");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_settings_keep_their_size_on_every_page() {
    let (root, home) = sandbox("settings-size");
    let mut h = harness(&home);
    h.resize(1100, 700);
    h.send(Msg::OpenSettings);
    let mut cards = Vec::new();
    for page in SettingsPage::ALL {
        h.send(Msg::SettingsPage(page));
        h.settle();
        cards.push(h.rect("settings-dialog").unwrap());
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(cards.windows(2).all(|pair| pair[0] == pair[1]), "{cards:?}");
}

#[test]
fn a_dialog_that_asks_for_text_can_be_typed_into_at_once() {
    let (root, home) = sandbox("dialogs-focus");
    let mut problems = Vec::new();
    let mut seen = 0;
    for screen in screens::all().filter(|screen| screen.id != crate::screens_edit::id::FIELD_MENU) {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        let nodes = h.tree().unwrap().nodes;
        if !nodes.iter().any(|node| node.key.as_str() == NAME_FIELD) {
            continue;
        }
        seen += 1;
        let focused = nodes.iter().find(|node| node.focused).map(|node| node.key.as_str());
        // a login begins with the name of the user when the server asks for it
        let first = [crate::server_login::USER_KEY, NAME_FIELD]
            .into_iter()
            .find(|key| nodes.iter().any(|node| node.key.as_str() == *key));
        if focused != first {
            problems.push(format!("{}: {focused:?}", screen.id));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(seen > 8, "only {seen} dialogs");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn enter_never_deletes_what_the_dialog_only_asks_about() {
    let dir = fixture("dialogs-enter");
    let mut h = harness(&dir);
    h.key(Key::Down).unwrap();
    let path = h.app().tab().selected_paths()[0].clone();
    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    assert!(h.app().dialog.is_some());
    h.key(Key::Enter).unwrap();
    h.settle();
    assert_eq!(h.app().dialog, None, "Enter is Cancel");
    assert!(path.exists());

    h.press_key(Key::Delete, Modifiers::SHIFT).unwrap();
    h.settle();
    h.key(Key::Tab).unwrap();
    h.key(Key::Enter).unwrap();
    wait_for(&mut h, "Tab goes on to Delete", |app| {
        app.dialog.is_none() && app.deleting.is_empty() && !path.exists()
    });
    let _ = std::fs::remove_dir_all(&dir);
}
