//! Golden trees of the screens registry: every visible node's key, role, name and text, compared with the files in
//! `app/tests/golden/`. A structural change shows as a diff in review; the text is stable where pixels are not (fonts,
//! antialiasing). Refresh deliberately with `UPDATE_GOLDEN=1 cargo test -p mykrut golden` after looking at the screen
//! (`just shot ID`).

use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

use zelazo::test::Harness;

use crate::{
    model::FileManager,
    screens,
    tests::{harness, isolate_cache},
};

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// Dates, free space and the sandbox location change between runs and are left out or masked.
fn is_volatile(key: &str, text: &str) -> bool {
    let date = text.len() >= 10
        && text.get(..10).is_some_and(|d| {
            d.chars()
                .enumerate()
                .all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
        });
    // a file system without birth times gives "-" in the Created cells instead of a date
    let birth = key.contains("-row-") && key.ends_with(crate::columns::Column::Created.key());
    date || birth
        || key == "status-free"
        || key == "root-usage-text"
        || key.ends_with("-usage")
        || key.strip_suffix("-value") == Some(crate::props_header::FREE_LINE)
}

/// The Owner and Group cells of the list name whoever runs the tests.
fn is_owner_cell(key: &str) -> bool {
    let owner = crate::columns::Column::Owner.key();
    let group = crate::columns::Column::Group.key();
    if key.strip_suffix("-value") == Some(crate::details_pane::OWNER_FACT) {
        return true;
    }
    key.contains("-row-")
        && key
            .rsplit('-')
            .next()
            .is_some_and(|last| last == owner || last == group)
}

/// The trash lives under the process-wide `XDG_DATA_HOME` that parallel tests also fill, so its content is not stable;
/// its path is below the checkout (`test_root`), so the breadcrumbs of a trash screen depend on where that is.
fn is_shared_trash(screen: &str, key: &str) -> bool {
    let trash_screen = screen == screens::id::TRASH || screen == screens::id::EMPTY_TRASH;
    // the recent list is the process-wide XDG_DATA_HOME one too, which a harness test writes
    let listing_shared = screen == screens::id::TRASH || screen == screens::id::RECENT;
    (listing_shared && (key.starts_with("t0-") || key.starts_with("files-") || key == "status"))
        || (trash_screen && key.starts_with("crumb"))
}

/// The owner of the sandbox files is whoever runs the tests.
fn this_owner() -> String {
    // SAFETY: getuid and getgid cannot fail and touch no memory.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    format!(
        "{}:{}",
        mykrut_core::uid_map::format_user(uid),
        mykrut_core::uid_map::format_group(gid)
    )
}

/// The process id at a fixed length: how many crumbs fit depends on the length of the folder names in the path.
fn process_tag() -> String {
    format!("{:07}", std::process::id())
}

fn summary(h: &mut Harness<FileManager>, root: &str, screen: &str) -> String {
    let owner = this_owner();
    let mut out = String::new();
    for node in h.tree().unwrap().nodes.iter().filter(|n| n.visible) {
        let key = node.key.as_str();
        let name = node.name.as_deref().unwrap_or("");
        let text = if is_owner_cell(key) {
            "<owner>"
        } else {
            node.text.as_deref().unwrap_or("")
        };
        if is_volatile(key, text) || is_shared_trash(screen, key) {
            continue;
        }
        let line = format!("{key} {:?} {name:?} {text:?}", node.role)
            .replace(root, "<root>")
            .replace(&owner, "<owner>");
        let _ = writeln!(out, "{}", line.replace(&process_tag(), "<pid>"));
    }
    out
}

#[test]
fn every_screen_matches_its_golden_tree() {
    isolate_cache();
    // the crumb keys in the trees count path components, so the root stays at the short, fixed depth of the temp dir
    let root = std::env::temp_dir().join(format!("mykrut-golden-{}", process_tag()));
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home").join("user");
    std::fs::create_dir_all(&home).unwrap();
    crate::mock::populate(&root, &home).unwrap();
    for entry in std::fs::read_dir(home.join("Documents")).unwrap().flatten() {
        if !entry.file_name().to_string_lossy().is_ascii() {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    std::fs::create_dir_all(golden_dir()).unwrap();
    let mut problems = Vec::new();
    for screen in screens::all() {
        let _applications = crate::tests::applications_lock();
        let mut h = harness(&home);
        screens::find(screen.id).unwrap().show(&mut h, &home);
        let actual = summary(&mut h, &root.display().to_string(), screen.id);
        let file = golden_dir().join(format!("{}.tree", screen.id));
        if update {
            std::fs::write(&file, &actual).unwrap();
            continue;
        }
        match std::fs::read_to_string(&file) {
            Ok(expected) if expected == actual => {}
            Ok(expected) => {
                let (a, e): (Vec<_>, Vec<_>) = (actual.lines().collect(), expected.lines().collect());
                let first = a
                    .iter()
                    .zip(&e)
                    .position(|(x, y)| x != y)
                    .unwrap_or(a.len().min(e.len()));
                problems.push(format!(
                    "{}: differs from {} at line {}: expected {:?}, got {:?}",
                    screen.id,
                    file.display(),
                    first + 1,
                    e.get(first),
                    a.get(first)
                ));
            }
            Err(_) => problems.push(format!(
                "{}: no golden file {}, run with UPDATE_GOLDEN=1",
                screen.id,
                file.display()
            )),
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
