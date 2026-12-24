//! The steps that can be undone and how they go back and forth.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use mykrut_core::{CancelFlag, Op, bulk_apply::levels, trash_io::restore_by_original};
use tracing::warn;

use crate::{errors, i18n::tr};

/// A finished file operation that can be undone and redone.
#[derive(Clone, Debug, PartialEq)]
pub enum UndoOp {
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    /// A created item; undone by moving it to the trash.
    Create {
        path: PathBuf,
    },
    Trash {
        paths: Vec<PathBuf>,
    },
    Move {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    /// A copy or move into a folder.
    Transfer(Box<Transferred>),
    Batch(Vec<Self>),
}

/// What a copy or move left, from the outcome of the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transferred {
    pub op: Op,
    /// The items as the user sees them, a merged folder as a whole.
    pub landed: Vec<PathBuf>,
    /// (source, destination) of what is new at the destination; undoing touches nothing else there.
    pub made: Vec<(PathBuf, PathBuf)>,
    /// (source, destination) of folders a move emptied into one that was there, parents last.
    pub merged: Vec<(PathBuf, PathBuf)>,
    /// What took the place of an entry that is gone for good.
    pub replaced: Vec<PathBuf>,
}

/// How undoing or redoing a step went. Every part is tried, so one file that cannot go back holds up no other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turned {
    pub done: Option<UndoOp>,
    /// What stayed as it was.
    pub left: Option<UndoOp>,
    /// The first failure.
    pub error: Option<String>,
}

impl Turned {
    fn whole(op: UndoOp, result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Self {
                done: Some(op),
                ..Self::default()
            },
            Err(error) => Self {
                left: Some(op),
                error: Some(error),
                ..Self::default()
            },
        }
    }

    /// Turns every item on its own and makes steps of those that went and those that stayed.
    fn each<T>(items: Vec<T>, turn: impl Fn(&T) -> Result<(), String>, step: impl Fn(Vec<T>) -> UndoOp) -> Self {
        let mut error = None;
        let (done, left): (Vec<T>, Vec<T>) = items.into_iter().partition(|item| match turn(item) {
            Ok(()) => true,
            Err(e) => {
                error.get_or_insert(e);
                false
            }
        });
        Self {
            done: (!done.is_empty()).then(|| step(done)),
            left: (!left.is_empty()).then(|| step(left)),
            error,
        }
    }
}

fn rename_path(from: &Path, to: &Path) -> Result<(), String> {
    match mykrut_core::rename_no_replace(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Err(errors::at(to, tr("An item with this name already exists")))
        }
        Err(e) if e.kind() == ErrorKind::CrossesDevices => move_across(from, to),
        Err(e) => Err(errors::io_at(from, &e)),
    }
}

/// A move back over a file system boundary: copy and remove through the transfer engine, then give the result the
/// recorded name (the engine keeps the source name and avoids clashes).
fn move_across(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(errors::at(to, tr("An item with this name already exists")));
    }
    let dest_dir = to.parent().ok_or_else(|| errors::at(to, tr("This is not a folder")))?;
    let outcome = mykrut_core::run_copy(&[from.to_path_buf()], dest_dir, Op::Move, &CancelFlag::new(), |_| {});
    if let Some(err) = outcome.errors.first() {
        return Err(errors::copy(err));
    }
    match outcome.dests.first() {
        Some((_, landed)) if landed != to => {
            mykrut_core::rename_no_replace(landed, to).map_err(|e| errors::io_at(landed, &e))
        }
        Some(_) => Ok(()),
        None => Err(errors::at(from, tr("The item was not moved"))),
    }
}

/// Every pair at once through temporary names, so names exchanged inside the batch (a -> b, b -> a) can be reversed.
fn rename_all(pairs: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    mykrut_core::bulk_apply::apply(pairs).map_err(|e| errors::renaming(&e))
}

fn rename_pairs(ops: &[UndoOp]) -> Option<Vec<(PathBuf, PathBuf)>> {
    ops.iter()
        .map(|op| match op {
            UndoOp::Rename { from, to } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect()
}

fn trash(path: &Path) -> Result<(), String> {
    mykrut_core::move_to_trash([path])
        .map(|_| ())
        .map_err(|e| errors::file_op(&e))
}

fn restore(path: &Path) -> Result<(), String> {
    restore_by_original(path).map_err(|e| errors::restoring(&e))
}

impl Transferred {
    fn with(&self, made: Vec<(PathBuf, PathBuf)>) -> UndoOp {
        UndoOp::Transfer(Box::new(Self { made, ..self.clone() }))
    }

    fn undo(self) -> Turned {
        if self.made.is_empty() {
            return Turned::whole(UndoOp::Transfer(Box::new(self)), Ok(()));
        }
        if self.op == Op::Move {
            // the emptied folders first, their own times are lost
            for (folder, _) in self.merged.iter().rev() {
                if let Err(err) = std::fs::create_dir_all(folder) {
                    warn!(folder = %folder.display(), ?err, "emptied folder not made again");
                }
            }
        }
        let made = self.made.clone();
        let back = |(src, dest): &(PathBuf, PathBuf)| match self.op {
            Op::Copy => trash(dest),
            Op::Move => rename_path(dest, src),
        };
        Turned::each(made, back, |made| self.with(made))
    }

    fn redo(self) -> Turned {
        if self.made.is_empty() {
            return Turned::whole(UndoOp::Transfer(Box::new(self)), Ok(()));
        }
        let made = self.made.clone();
        let again = |(src, dest): &(PathBuf, PathBuf)| match self.op {
            Op::Copy => restore(dest),
            Op::Move => rename_path(src, dest),
        };
        let turned = Turned::each(made, again, |made| self.with(made));
        if self.op == Op::Move {
            for (folder, _) in &self.merged {
                // one that holds something by now stays
                let _ = std::fs::remove_dir(folder);
            }
        }
        turned
    }
}

impl UndoOp {
    /// What the step did, for the Undo and Redo entries of the Edit menu.
    pub fn what(&self) -> &'static str {
        match self {
            Self::Rename { .. } => "rename",
            Self::Create { .. } => "create",
            Self::Trash { .. } => "move to trash",
            Self::Move { .. } => "move",
            Self::Transfer(t) if t.op == Op::Move => "move",
            Self::Transfer(_) => "copy",
            Self::Batch(ops) => {
                let mut kinds = ops.iter().map(Self::what);
                let first = kinds.next().unwrap_or("changes");
                if kinds.all(|k| k == first) { first } else { "changes" }
            }
        }
    }

    /// Where the step took `path`, itself or inside a folder it renamed or moved (`undone`: where undoing it did).
    pub fn relocated(&self, path: &Path, undone: bool) -> Option<PathBuf> {
        let step = |path: &Path, from: &Path, to: &Path| {
            let (from, to) = if undone { (to, from) } else { (from, to) };
            let inside = path.strip_prefix(from).ok()?;
            // Path::join("") would add a trailing slash.
            Some(if inside.as_os_str().is_empty() {
                to.to_path_buf()
            } else {
                to.join(inside)
            })
        };
        match self {
            Self::Rename { from, to } => step(path, from, to),
            Self::Move { pairs } => pairs.iter().find_map(|(from, to)| step(path, from, to)),
            Self::Transfer(t) if t.op == Op::Move => {
                let merged = t
                    .merged
                    .iter()
                    .filter(|(from, to)| path == if undone { to } else { from });
                t.made.iter().chain(merged).find_map(|(from, to)| step(path, from, to))
            }
            // a bulk rename happens at once: in 1 -> 2, 2 -> 3 the first file does not end up as 3
            Self::Batch(ops) if let Some(pairs) = rename_pairs(ops) => {
                let follow = |at: Option<PathBuf>, level: &[(PathBuf, PathBuf)]| {
                    let path = at.as_deref().unwrap_or(path);
                    let next = level.iter().find_map(|(from, to)| step(path, from, to));
                    next.or(at)
                };
                if undone {
                    levels(&pairs).rev().fold(None, follow)
                } else {
                    levels(&pairs).fold(None, follow)
                }
            }
            Self::Batch(ops) => {
                let follow =
                    |at: Option<PathBuf>, op: &Self| op.relocated(at.as_deref().unwrap_or(path), undone).or(at);
                if undone {
                    ops.iter().rev().fold(None, follow)
                } else {
                    ops.iter().fold(None, follow)
                }
            }
            Self::Create { .. } | Self::Trash { .. } | Self::Transfer(_) => None,
        }
    }

    /// What the step replaced for good; undoing it cannot bring that back.
    pub fn lost(&self) -> usize {
        match self {
            Self::Transfer(t) => t.replaced.len(),
            _ => 0,
        }
    }

    /// Undoing it changes nothing.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Transfer(t) if t.made.is_empty())
    }

    pub fn undo(self) -> Turned {
        match self {
            Self::Rename { ref from, ref to } => {
                let result = rename_path(to, from);
                Turned::whole(self, result)
            }
            Self::Create { ref path } => {
                let result = trash(path);
                Turned::whole(self, result)
            }
            Self::Trash { paths } => Turned::each(paths, |p| restore(p), |paths| Self::Trash { paths }),
            Self::Move { pairs } => Turned::each(
                pairs,
                |(src, dest)| rename_path(dest, src),
                |pairs| Self::Move { pairs },
            ),
            Self::Transfer(transferred) => transferred.undo(),
            Self::Batch(ops) => match rename_pairs(&ops) {
                Some(pairs) => {
                    let back: Vec<_> = pairs.into_iter().rev().map(|(from, to)| (to, from)).collect();
                    Turned::whole(Self::Batch(ops), rename_all(&back))
                }
                None => turn_batch(ops, true),
            },
        }
    }

    pub fn redo(self) -> Turned {
        match self {
            Self::Rename { ref from, ref to } => {
                let result = rename_path(from, to);
                Turned::whole(self, result)
            }
            Self::Create { ref path } => {
                let result = restore(path);
                Turned::whole(self, result)
            }
            Self::Trash { paths } => Turned::each(paths, |p| trash(p), |paths| Self::Trash { paths }),
            Self::Move { pairs } => Turned::each(
                pairs,
                |(src, dest)| rename_path(src, dest),
                |pairs| Self::Move { pairs },
            ),
            Self::Transfer(transferred) => transferred.redo(),
            Self::Batch(ops) => match rename_pairs(&ops) {
                Some(pairs) => {
                    let result = rename_all(&pairs);
                    Turned::whole(Self::Batch(ops), result)
                }
                None => turn_batch(ops, false),
            },
        }
    }
}

/// One step after the other, the last first when they are undone. A failure ends it: the files that did not leave a
/// new folder must keep the folder from going to the trash.
fn turn_batch(mut ops: Vec<UndoOp>, undo: bool) -> Turned {
    let mut done = Vec::new();
    let mut turned = Turned::default();
    if undo {
        ops.reverse();
    }
    let mut rest = ops.into_iter();
    let mut left = Vec::new();
    for op in rest.by_ref() {
        let part = if undo { op.undo() } else { op.redo() };
        done.extend(part.done);
        left.extend(part.left);
        if part.error.is_some() {
            turned.error = part.error;
            break;
        }
    }
    left.extend(rest);
    if undo {
        done.reverse();
        left.reverse();
    }
    turned.done = (!done.is_empty()).then_some(UndoOp::Batch(done));
    turned.left = (!left.is_empty()).then_some(UndoOp::Batch(left));
    turned
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::tests::test_root().join(format!("undo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_step_is_named_by_what_all_its_parts_did() {
        let rename = || UndoOp::Rename {
            from: PathBuf::from("a"),
            to: PathBuf::from("b"),
        };
        let create = || UndoOp::Create {
            path: PathBuf::from("c"),
        };
        assert_eq!(UndoOp::Batch(vec![rename(), rename()]).what(), "rename");
        assert_eq!(UndoOp::Batch(vec![create()]).what(), "create");
        assert_eq!(UndoOp::Batch(vec![rename(), create()]).what(), "changes");
        assert_eq!(UndoOp::Batch(Vec::new()).what(), "changes");
    }

    #[test]
    fn a_batch_of_renames_that_swaps_names_undoes_and_redoes() {
        let dir = scratch("swap");
        let (a, b) = (dir.join("a"), dir.join("b"));
        fs::write(&a, "was a").unwrap();
        fs::write(&b, "was b").unwrap();
        let pairs = vec![(a.clone(), b.clone()), (b.clone(), a.clone())];
        rename_all(&pairs).unwrap();
        let op = UndoOp::Batch(
            pairs
                .into_iter()
                .map(|(from, to)| UndoOp::Rename { from, to })
                .collect(),
        );
        assert_eq!(fs::read_to_string(&a).unwrap(), "was b");
        let op = op.undo().done.unwrap();
        assert_eq!(fs::read_to_string(&a).unwrap(), "was a");
        assert_eq!(fs::read_to_string(&b).unwrap(), "was b");
        assert_eq!(op.redo().left, None);
        assert_eq!(fs::read_to_string(&a).unwrap(), "was b");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn undo_never_replaces_a_file_created_meanwhile() {
        let dir = scratch("clobber");
        let (old, new) = (dir.join("old"), dir.join("new"));
        fs::write(&new, "renamed").unwrap();
        fs::write(&old, "made later").unwrap();
        let err = UndoOp::Rename {
            from: old.clone(),
            to: new,
        }
        .undo()
        .error
        .unwrap();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(fs::read_to_string(&old).unwrap(), "made later");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_cross_device_fallback_restores_the_recorded_name() {
        let dir = scratch("across");
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("dest/tree (1)")).unwrap();
        fs::write(dir.join("dest/tree (1)/f"), "inside").unwrap();
        fs::create_dir_all(dir.join("dest/tree")).unwrap();
        move_across(&dir.join("dest/tree (1)"), &dir.join("src/tree")).unwrap();
        assert_eq!(fs::read_to_string(dir.join("src/tree/f")).unwrap(), "inside");
        assert!(!dir.join("dest/tree (1)").exists());
        assert!(move_across(&dir.join("dest/tree"), &dir.join("src/tree")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
