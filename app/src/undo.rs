use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use mykrut_core::{CancelFlag, Op, trash_io::restore_by_original};
use zelazo::app::{Element, Task, ViewCx};

use crate::{
    errors,
    i18n::{tr, trf},
    model::{FileManager, Msg},
    status_bar::status_button,
};

const UNDO_OFFER_TIMER: &str = "undo-offer";
const UNDO_OFFER_TIME: Duration = Duration::from_secs(8);
pub(crate) const UNDO_OFFER_BUTTON: &str = "status-undo";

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
    /// Copies made at `dests`; undone by moving them to the trash.
    Copy {
        dests: Vec<PathBuf>,
    },
    Batch(Vec<Self>),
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

fn trash(paths: &[PathBuf]) -> Result<(), String> {
    mykrut_core::move_to_trash(paths)
        .map(|_| ())
        .map_err(|e| errors::file_op(&e))
}

fn restore(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        restore_by_original(p).map_err(|e| errors::restoring(&e))?;
    }
    Ok(())
}

impl UndoOp {
    /// What the step did, for the Undo and Redo entries of the Edit menu.
    pub fn what(&self) -> &'static str {
        match self {
            Self::Rename { .. } => "rename",
            Self::Create { .. } => "create",
            Self::Trash { .. } => "move to trash",
            Self::Move { .. } => "move",
            Self::Copy { .. } => "copy",
            Self::Batch(ops) => {
                let mut kinds = ops.iter().map(Self::what);
                let first = kinds.next().unwrap_or("changes");
                if kinds.all(|k| k == first) { first } else { "changes" }
            }
        }
    }

    /// Where the step took `path`, itself or inside a folder it renamed or moved (`undone`: where undoing it did).
    pub fn relocated(&self, path: &Path, undone: bool) -> Option<PathBuf> {
        let step = |from: &Path, to: &Path| {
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
            Self::Rename { from, to } => step(from, to),
            Self::Move { pairs } => pairs.iter().find_map(|(from, to)| step(from, to)),
            // a bulk rename happens at once: in 1 -> 2, 2 -> 3 the first file does not end up as 3
            Self::Batch(ops) if rename_pairs(ops).is_some() => ops.iter().find_map(|op| op.relocated(path, undone)),
            Self::Batch(ops) => {
                let follow =
                    |at: Option<PathBuf>, op: &Self| op.relocated(at.as_deref().unwrap_or(path), undone).or(at);
                if undone {
                    ops.iter().rev().fold(None, follow)
                } else {
                    ops.iter().fold(None, follow)
                }
            }
            Self::Create { .. } | Self::Trash { .. } | Self::Copy { .. } => None,
        }
    }

    pub fn undo(&self) -> Result<(), String> {
        match self {
            Self::Rename { from, to } => rename_path(to, from),
            Self::Create { path } => trash(std::slice::from_ref(path)),
            Self::Trash { paths } => restore(paths),
            Self::Move { pairs } => pairs.iter().try_for_each(|(src, dest)| rename_path(dest, src)),
            Self::Copy { dests } => trash(dests),
            Self::Batch(ops) => match rename_pairs(ops) {
                Some(pairs) => rename_all(&pairs.into_iter().map(|(from, to)| (to, from)).collect::<Vec<_>>()),
                None => ops.iter().rev().try_for_each(Self::undo),
            },
        }
    }

    pub fn redo(&self) -> Result<(), String> {
        match self {
            Self::Rename { from, to } => rename_path(from, to),
            Self::Create { path } => restore(std::slice::from_ref(path)),
            Self::Trash { paths } => trash(paths),
            Self::Move { pairs } => pairs.iter().try_for_each(|(src, dest)| rename_path(src, dest)),
            Self::Copy { dests } => restore(dests),
            Self::Batch(ops) => match rename_pairs(ops) {
                Some(pairs) => rename_all(&pairs),
                None => ops.iter().try_for_each(Self::redo),
            },
        }
    }
}

impl FileManager {
    /// Shows the Undo button after a message recorded a step (`depth` is the stack before it) and hides it later.
    pub(crate) fn offer_undo(&mut self, depth: usize) -> Task<Msg> {
        match self.undo_stack.len().cmp(&depth) {
            std::cmp::Ordering::Greater => {
                self.undo_offer = true;
                Task::timer(UNDO_OFFER_TIMER, UNDO_OFFER_TIME, Msg::UndoOfferExpired)
            }
            std::cmp::Ordering::Less => {
                self.undo_offer = false;
                Task::none()
            }
            std::cmp::Ordering::Equal => Task::none(),
        }
    }

    /// The status bar button of the offer; an empty slot when there is nothing to offer.
    pub(crate) fn undo_offer_button(&self, cx: &ViewCx) -> Element<Msg> {
        match self.undo_stack.last().filter(|_| self.undo_offer) {
            Some(op) => {
                let label = trf("Undo {step}", &[("step", tr(op.what()))]);
                status_button(cx, UNDO_OFFER_BUTTON, label, Msg::Undo)
            }
            None => Element::container(UNDO_OFFER_BUTTON),
        }
    }

    pub(crate) fn record(&mut self, op: UndoOp) {
        self.follow_paths(&op, false);
        self.select_results(&op, false);
        self.undo_stack.push(op);
        self.redo_stack.clear();
    }

    /// Keeps what is stored by path (stars, pins, folder icons) with the items the step moved.
    fn follow_paths(&mut self, op: &UndoOp, undone: bool) {
        self.follow_stars(op, undone);
        self.follow_pins(op, undone);
        self.follow_colors(op, undone);
        self.follow_pictures(op, undone);
    }

    pub(crate) fn apply_undo(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(msg, Msg::Undo | Msg::Redo) {
            self.mark_selections();
        }
        match msg {
            Msg::Undo => {
                let Some(op) = self.undo_stack.pop() else {
                    return Task::none();
                };
                return Task::run(move || match op.undo() {
                    Ok(()) => Msg::UndoDone {
                        op,
                        undone: true,
                        error: None,
                    },
                    Err(e) => Msg::UndoDone {
                        op,
                        undone: true,
                        error: Some(e),
                    },
                });
            }
            Msg::Redo => {
                let Some(op) = self.redo_stack.pop() else {
                    return Task::none();
                };
                return Task::run(move || match op.redo() {
                    Ok(()) => Msg::UndoDone {
                        op,
                        undone: false,
                        error: None,
                    },
                    Err(e) => Msg::UndoDone {
                        op,
                        undone: false,
                        error: Some(e),
                    },
                });
            }
            Msg::UndoDone { op, undone, error } => {
                match error {
                    Some(e) => {
                        self.error = Some(e);
                        if undone {
                            self.undo_stack.push(op);
                        } else {
                            self.redo_stack.push(op);
                        }
                    }
                    None if undone => {
                        self.follow_paths(&op, true);
                        self.select_results(&op, true);
                        self.status_note = Some(tr("Undone").to_owned());
                        self.redo_stack.push(op);
                    }
                    None => {
                        self.follow_paths(&op, false);
                        self.select_results(&op, false);
                        self.status_note = Some(tr("Redone").to_owned());
                        self.undo_stack.push(op);
                    }
                }
                return self.reload_all();
            }
            Msg::UndoOfferExpired => self.undo_offer = false,
            Msg::Done { note, op } => {
                self.status_note = Some(note);
                if let Some(op) = op {
                    self.record(op);
                }
                return self.reload_all();
            }
            _ => {}
        }
        Task::none()
    }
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
        op.undo().unwrap();
        assert_eq!(fs::read_to_string(&a).unwrap(), "was a");
        assert_eq!(fs::read_to_string(&b).unwrap(), "was b");
        op.redo().unwrap();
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
        .unwrap_err();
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
