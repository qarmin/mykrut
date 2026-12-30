//! The question about a copied or moved folder whose name is taken by another folder (Nautilus' "Merge folder?"),
//! asked for every such folder before anything is copied. Folders inside a merged one merge without a question; files
//! with the same name are asked about one by one.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use mykrut_core::{Conflict, unique_folder_destination, validate_name};

use crate::conflict_sides::is_real_dir;

/// The answer that merges; the engine never replaces a folder by a folder.
pub const MERGE: Conflict = Conflict::Overwrite;

/// What is left to transfer after the questions.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub paths: Vec<PathBuf>,
    /// The folders that go under another name.
    pub names: BTreeMap<PathBuf, OsString>,
    pub skipped: u64,
    pub cancelled: bool,
}

fn same_entry(a: &Path, b: &Path) -> bool {
    let id = |path: &Path| std::fs::symlink_metadata(path).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some_and(|a| Some(a) == id(b))
}

fn needs_question(source: &Path, target: &Path) -> bool {
    is_real_dir(target) && is_real_dir(source) && !same_entry(source, target)
}

enum Place {
    Own,
    Named(OsString),
    Skipped,
    Cancelled,
}

/// Asks about `source` until its name is settled; `remembered` answers for the rest once the user said so.
fn settle(
    source: &Path,
    dest: &Path,
    remembered: &mut Option<Conflict>,
    ask: &mut impl FnMut(&Path, Option<&Path>) -> (Conflict, bool),
) -> Place {
    let Some(own_name) = source.file_name() else {
        return Place::Own;
    };
    let mut name = own_name.to_owned();
    loop {
        let existing = dest.join(&name);
        if !needs_question(source, &existing) {
            break;
        }
        let choice = remembered.clone().unwrap_or_else(|| {
            let (choice, remember) = ask(&existing, Some(source));
            if remember {
                *remembered = Some(choice.clone());
            }
            choice
        });
        match choice {
            MERGE => break,
            Conflict::KeepBoth => {
                if let Some(free) = unique_folder_destination(dest, &name).file_name() {
                    name = free.to_owned();
                }
                break;
            }
            // an invalid name is asked about again, like one another folder has
            Conflict::RenameTo(new) if new.to_str().is_some_and(|n| validate_name(n).is_ok()) => name = new,
            Conflict::RenameTo(_) => {}
            Conflict::Skip => return Place::Skipped,
            Conflict::Cancel => return Place::Cancelled,
        }
    }
    if name == own_name {
        Place::Own
    } else {
        Place::Named(name)
    }
}

/// `ask` gets the existing folder and the incoming one and answers with a choice and whether it holds for the rest.
pub fn place(paths: &[PathBuf], dest: &Path, mut ask: impl FnMut(&Path, Option<&Path>) -> (Conflict, bool)) -> Placed {
    let mut placed = Placed::default();
    let mut remembered = None;
    for source in paths {
        match settle(source, dest, &mut remembered, &mut ask) {
            Place::Own => {}
            Place::Named(name) => {
                placed.names.insert(source.clone(), name);
            }
            Place::Skipped => {
                placed.skipped += 1;
                continue;
            }
            Place::Cancelled => {
                placed.cancelled = true;
                break;
            }
        }
        placed.paths.push(source.clone());
    }
    placed
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let root = crate::tests::test_root().join(format!("mykrut-place-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["src/a", "src/b", "dst/a", "dst/b"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("src/f"), b"x").unwrap();
        fs::write(root.join("dst/f"), b"y").unwrap();
        (root.join("src"), root.join("dst"))
    }

    fn sources(src: &Path) -> Vec<PathBuf> {
        ["a", "f", "b"].map(|n| src.join(n)).to_vec()
    }

    #[test]
    fn only_folders_over_folders_are_asked_about_and_an_answer_for_all_is_kept() {
        let (src, dst) = scratch("all");
        let mut asked = Vec::new();
        let placed = place(&sources(&src), &dst, |existing, _| {
            asked.push(existing.to_path_buf());
            (Conflict::Skip, true)
        });
        assert_eq!(asked, [dst.join("a")]);
        assert_eq!(placed.paths, [src.join("f")]);
        assert_eq!(placed.skipped, 2);
        fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_name_that_is_taken_or_invalid_is_asked_about_again() {
        let (src, dst) = scratch("rename");
        let mut answers = ["b", "x/y", "new"].into_iter();
        let placed = place(&[src.join("a")], &dst, |_, _| {
            (Conflict::RenameTo(answers.next().unwrap().into()), false)
        });
        assert_eq!(placed.names.get(&src.join("a")).unwrap(), "new");
        assert_eq!(answers.next(), None);
        fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_folder_pasted_where_it_is_asks_nothing() {
        let (src, _) = scratch("same");
        let placed = place(&[src.join("a")], &src, |_, _| panic!("asked"));
        assert_eq!(placed.paths, [src.join("a")]);
        assert!(placed.names.is_empty());
        fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }
}
