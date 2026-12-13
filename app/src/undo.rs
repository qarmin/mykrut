use std::path::{Path, PathBuf};

use mykrut_core::trash_io::restore_by_original;
use zelazo::app::Task;

use crate::model::{FileManager, Msg};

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
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(format!("{} already exists", to.display()));
    }
    std::fs::rename(from, to).map_err(|e| format!("{}: {e}", from.display()))
}

fn trash(paths: &[PathBuf]) -> Result<(), String> {
    mykrut_core::move_to_trash(paths).map(|_| ()).map_err(|e| e.to_string())
}

fn restore(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        restore_by_original(p).map_err(|e| format!("{e:#}"))?;
    }
    Ok(())
}

impl UndoOp {
    pub fn undo(&self) -> Result<(), String> {
        match self {
            Self::Rename { from, to } => rename_path(to, from),
            Self::Create { path } => trash(std::slice::from_ref(path)),
            Self::Trash { paths } => restore(paths),
            Self::Move { pairs } => pairs.iter().try_for_each(|(src, dest)| rename_path(dest, src)),
            Self::Copy { dests } => trash(dests),
            Self::Batch(ops) => ops.iter().rev().try_for_each(Self::undo),
        }
    }

    pub fn redo(&self) -> Result<(), String> {
        match self {
            Self::Rename { from, to } => rename_path(from, to),
            Self::Create { path } => restore(std::slice::from_ref(path)),
            Self::Trash { paths } => trash(paths),
            Self::Move { pairs } => pairs.iter().try_for_each(|(src, dest)| rename_path(src, dest)),
            Self::Copy { dests } => restore(dests),
            Self::Batch(ops) => ops.iter().try_for_each(Self::redo),
        }
    }
}

impl FileManager {
    pub(crate) fn record(&mut self, op: UndoOp) {
        self.undo_stack.push(op);
        self.redo_stack.clear();
    }

    pub(crate) fn apply_undo(&mut self, msg: Msg) -> Task<Msg> {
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
                        self.status_note = Some("Undone".to_owned());
                        self.redo_stack.push(op);
                    }
                    None => {
                        self.status_note = Some("Redone".to_owned());
                        self.undo_stack.push(op);
                    }
                }
                return self.reload_all();
            }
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
