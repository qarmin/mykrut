//! Every screen in both languages: nothing is cut off and no button is pushed out of its dialog or bar.

use zelazo::{
    ir::{Layer, Role},
    test::{TreeDump, TreeNode},
};

use crate::{i18n::Language, model::Msg, screens, screens_preview::Preview, tests::harness, tests_screens::sandbox};

/// Rounding of the layout.
const TOLERANCE: f32 = 1.0;

/// Nodes wider than the room their parent has, which stick out at its start: a row aligned to its end (the buttons of a
/// dialog) does that, and `diagnostics()` reports only what is past the end.
fn sticking_out(tree: &TreeDump) -> Vec<String> {
    let out = |node: &TreeNode| {
        let parent = tree.nodes.get(node.parent?)?;
        let inside = node.layer == parent.layer && parent.scroll.is_none() && parent.rect.width > 0.0;
        (node.visible && node.on_screen && inside && node.rect.x + TOLERANCE < parent.rect.x)
            .then(|| format!("{} by {} px", node.path, parent.rect.x - node.rect.x))
    };
    tree.nodes
        .iter()
        .filter(|n| n.layer != Layer::Drag && n.role != Role::Menu)
        .filter_map(out)
        .collect()
}

#[test]
fn every_screen_fits_in_english_and_in_polish() {
    let (root, home) = sandbox("fit");
    let mut problems = Vec::new();
    for screen in screens::all() {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        for language in [Language::English, Language::Polish] {
            h.send(Msg::Preview(Preview::Language(language)));
            h.settle();
            let diagnostics = h.diagnostics().unwrap();
            if !diagnostics.is_empty() {
                problems.push(format!("{} {language:?}: {diagnostics:?}", screen.id));
            }
            for node in sticking_out(&h.tree().unwrap()) {
                problems.push(format!("{} {language:?}: {node}", screen.id));
            }
        }
        crate::i18n::set_language(Language::English);
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
