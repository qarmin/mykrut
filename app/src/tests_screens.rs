use std::path::{Path, PathBuf};

use zelazo::{
    ir::EventKind,
    test::{Explore, Pose, PoseSweep},
};

use crate::{
    screens,
    tests::{harness, isolate_cache},
    tests_explore::set_jail,
};

pub(crate) fn sandbox(name: &str) -> (PathBuf, PathBuf) {
    isolate_cache();
    let root = crate::tests::test_root().join(format!("mykrut-screens-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home").join("user");
    std::fs::create_dir_all(&home).unwrap();
    crate::mock::populate(&root, &home).unwrap();
    // The bundled test fonts have no CJK glyphs, so that name would be a missing-glyph diagnostic wherever it is visible.
    for entry in std::fs::read_dir(home.join("Documents")).unwrap().flatten() {
        if !entry.file_name().to_string_lossy().is_ascii() {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    (root, home)
}

fn unnamed_clickables(h: &mut zelazo::test::Harness<crate::model::FileManager>) -> Vec<String> {
    h.tree()
        .unwrap()
        .nodes
        .iter()
        .filter(|n| n.visible && n.listens.contains(&EventKind::Press))
        .filter(|n| n.name.is_none() && n.text.is_none())
        .filter(|n| !n.key.as_str().contains("-row-") && !n.key.as_str().contains("-cell-"))
        .map(|n| format!("{} ({:?})", n.key.as_str(), n.role))
        .collect()
}

#[test]
fn every_screen_has_no_diagnostics_and_a_name_on_every_clickable_node() {
    let (root, home) = sandbox("static");
    let mut problems = Vec::new();
    for screen in screens::all() {
        let mut h = harness(&home);
        screen.show(&mut h, &home);
        let diagnostics = h.diagnostics().unwrap();
        if !diagnostics.is_empty() {
            problems.push(format!("{}: {diagnostics:?}", screen.id));
        }
        let unnamed = unnamed_clickables(&mut h);
        if !unnamed.is_empty() {
            problems.push(format!("{}: unnamed {unnamed:?}", screen.id));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn screen_ids_are_unique_and_found() {
    let mut ids: Vec<_> = screens::all().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), screens::all().count());
    assert!(screens::all().all(|s| screens::find(s.id).is_some()));
    assert!(screens::find("no-such-screen").is_none());
}

/// A repaint that leaves out one column of pixels at the edge of a menu's shadow or of the rubber band (zelazo,
/// `docs/EXTERNAL_DEPS.md`); a wider difference is a real fault.
fn shadow_edge(problem: &str) -> bool {
    problem.contains("E-RENDER-003") && problem.contains("within 1x")
}

/// Random clicks and keys from the screen `id` on, inside the jail set before.
fn explore_screen(id: &str, seed: u64, home: &Path) {
    let mut h = harness(home);
    screens::find(id).unwrap().show(&mut h, home);
    let plan = Explore::new(seed)
        .steps(60)
        .blind_percent(0)
        .themes(crate::settings_ui::both_themes())
        .keep_going()
        .max_seconds(30);
    let report = h.explore(&plan).unwrap();
    let faults: Vec<_> = report
        .errors()
        .filter(|problem| !shadow_edge(&problem.detail))
        .collect();
    assert!(
        faults.is_empty(),
        "{id}, seed {seed}: {}\n{faults:#?}",
        report.summary()
    );
}

#[test]
fn the_explorer_survives_the_screens_inside_a_jail() {
    let (root, home) = sandbox("explore");
    set_jail(Some(root.clone()));
    for id in [
        screens::id::LIST,
        screens::id::GRID,
        screens::id::SPLIT,
        screens::id::CONFLICT,
        screens::id::COPY_TO,
        screens::id::COPY_TO_NEW,
        screens::id::SETTINGS,
        screens::id::PROPERTIES_CHECKSUM,
        screens::id::BULK_REPLACE,
        screens::id::LIST_COLUMNS,
        screens::id::NEW_FOLDER_WITH,
        screens::id::PINNED,
        screens::id::DETAILS_PANE,
        crate::screens_edit::id::GRID_CAPTIONS,
        crate::screens_empty::id::SEARCH_NONE,
        crate::screens_empty::id::EMPTY_HIDDEN,
        crate::screens_empty::id::TRASH_FAILED,
        screens::id::CONNECT,
        // last: its mode switch saves the sidebar mode for the screens built after it
        screens::id::SIDE_TREE,
    ] {
        explore_screen(id, 7, &home);
    }
    set_jail(None);
    let _ = std::fs::remove_dir_all(&root);
    assert!(Path::new("/").exists());
}

#[test]
#[ignore = "about ten minutes; EXPLORE_SEED picks another walk"]
fn the_explorer_survives_every_screen() {
    let seed = std::env::var("EXPLORE_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(11);
    // a click there would have gio look for the servers
    let servers = [
        screens::id::CONNECT,
        crate::screens_sidebar::id::NETWORK,
        crate::screens_sidebar::id::NETWORK_SHARES,
        crate::screens_sidebar::id::SERVER_LOGIN,
        crate::screens_sidebar::id::SERVER_QUESTION,
        crate::screens_sidebar::id::CONNECTING,
    ];
    for screen in screens::all().filter(|s| !servers.contains(&s.id)) {
        // what the walk before deleted is there again
        let (root, home) = sandbox("explore-every");
        set_jail(Some(root.clone()));
        explore_screen(screen.id, seed, &home);
        set_jail(None);
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A hovered menu entry with a submenu opens it, and the submenu is drawn beside the entry it belongs to: the sweep
/// takes that for the entry painting outside its place.
fn opened_submenu(problem: &str) -> bool {
    problem.split_once(' ').is_some_and(|(key, fault)| {
        key.strip_prefix("context-menu-item-").is_some_and(|index| {
            fault.contains("paints_outside")
                && (fault.contains(&format!("\"by\":\"context-menu-menu-{index}\""))
                    || fault.contains(&format!("\"by\":\"context-menu-divider-{index}-"))
                    || fault.contains(&format!("\"by\":\"{key}-")))
                && !["label", "icon", "shortcut"]
                    .iter()
                    .any(|own| fault.contains(&format!("\"by\":\"{key}-{own}\"")))
        })
    })
}

#[test]
fn pose_sweeps_find_no_problems_on_dialogs_and_the_list() {
    let (root, home) = sandbox("poses");
    set_jail(Some(root.clone()));
    for id in [
        screens::id::LIST,
        screens::id::SETTINGS,
        screens::id::SETTINGS_VIEWS,
        screens::id::SETTINGS_BEHAVIOR,
        screens::id::SETTINGS_SHORTCUTS,
        screens::id::RUN_SCRIPT,
        screens::id::CONFLICT,
        screens::id::PROPERTIES,
        screens::id::PROPERTIES_PERMISSIONS,
        screens::id::PROPERTIES_OPEN_WITH,
        screens::id::PROPERTIES_CHECKSUM,
        screens::id::BULK_RENAME,
        screens::id::BULK_REPLACE,
        screens::id::BULK_CASE,
        screens::id::COPY_TO,
        screens::id::COPY_TO_NEW,
        crate::screens_sidebar::id::FOLDER_PICTURE_PICK,
        crate::screens_sidebar::id::FOLDER_PICTURES,
        screens::id::SIDE_TREE,
        screens::id::SIDE_TREE_MENU,
        screens::id::SIDE_TREE_DROP,
        screens::id::LIST_COLUMNS,
        screens::id::HEADER_MENU,
        screens::id::PROPERTIES_FOLDER_PERMISSIONS,
        screens::id::WINDOW_FRAME,
        screens::id::STARRED,
        screens::id::NEW_FOLDER_WITH,
        screens::id::PROPERTIES_MULTI_PERMISSIONS,
        screens::id::GRID_STARRED,
        screens::id::DETAILS_PANE,
        crate::screens_edit::id::GRID_CAPTIONS,
        screens::id::DETAILS_IMAGE,
        crate::screens_edit::id::PROPERTIES_FOLDER,
        crate::screens_edit::id::PATH_SUGGEST,
        crate::screens_empty::id::SEARCH_NONE,
        crate::screens_empty::id::EMPTY_HIDDEN,
        crate::screens_empty::id::TRASH_FAILED,
        crate::screens_edit::id::LIST_THUMBNAILS,
    ] {
        let mut h = harness(&home);
        screens::find(id).unwrap().show(&mut h, &home);
        let report = h
            .sweep_poses(&PoseSweep {
                poses: vec![Pose::Hovered, Pose::Focused],
                ..PoseSweep::default()
            })
            .unwrap();
        let problems: Vec<String> = report.problems().into_iter().filter(|p| !opened_submenu(p)).collect();
        assert!(problems.is_empty(), "{id}: {problems:#?}");
    }
    set_jail(None);
    let _ = std::fs::remove_dir_all(&root);
}
