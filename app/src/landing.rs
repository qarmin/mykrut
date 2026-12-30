//! What is selected after an operation: what it made, or the item after what it removed, as in Nemo.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mykrut_core::Op;
use zelazo::app::Task;

use crate::{
    listing::Shown,
    model::{FileManager, Msg},
    tab::Tab,
    undo_op::UndoOp,
};

/// The cursor and the anchor by their paths, to be found again in another listing of the folder.
pub struct Spot {
    cursor: Option<(usize, PathBuf)>,
    anchor: Option<PathBuf>,
}

impl UndoOp {
    /// Where the items are that the step (or undoing it) made, moved or renamed.
    pub fn landed(&self, undone: bool) -> Vec<&Path> {
        match self {
            Self::Rename { from, to } => vec![if undone { from } else { to }],
            Self::Create { path } if !undone => vec![path],
            Self::Transfer(t) if !undone => t.landed.iter().map(PathBuf::as_path).collect(),
            Self::Transfer(t) if t.op == Op::Move => t.made.iter().map(|(from, _)| from.as_path()).collect(),
            Self::Trash { paths } if undone => paths.iter().map(PathBuf::as_path).collect(),
            Self::Create { .. } | Self::Transfer(_) | Self::Trash { .. } => Vec::new(),
            Self::Move { pairs } => pairs
                .iter()
                .map(|(from, to)| if undone { from.as_path() } else { to.as_path() })
                .collect(),
            Self::Batch(ops) => ops.iter().flat_map(|op| op.landed(undone)).collect(),
        }
    }

    /// The items the step took away from their folders.
    fn taken(&self) -> Vec<&Path> {
        match self {
            Self::Trash { paths } => paths.iter().map(PathBuf::as_path).collect(),
            Self::Move { pairs } => pairs.iter().map(|(from, _)| from.as_path()).collect(),
            Self::Transfer(t) if t.op == Op::Move => {
                let gone = t.made.iter().chain(&t.merged);
                gone.map(|(from, _)| from.as_path()).collect()
            }
            Self::Batch(ops) => ops.iter().flat_map(Self::taken).collect(),
            Self::Rename { .. } | Self::Create { .. } | Self::Transfer(_) => Vec::new(),
        }
    }
}

impl Tab {
    pub fn spot(&self) -> Spot {
        let path = |row: Option<usize>| row.and_then(|r| self.entry(r)).map(|e| e.path.clone());
        Spot {
            cursor: self.cursor.zip(path(self.cursor)),
            anchor: path(self.anchor),
        }
    }

    /// Puts the cursor back on its item; when that is gone, on what took its place, without selecting it.
    pub fn return_to(&mut self, spot: Spot) {
        let row_of = |path: &Path| self.entries().position(|e| e.path.as_os_str() == path.as_os_str());
        let last = self.len().checked_sub(1);
        let cursor = spot
            .cursor
            .and_then(|(row, path)| row_of(&path).or_else(|| last.map(|last| row.min(last))));
        let anchor = spot.anchor.and_then(|path| row_of(&path));
        (self.cursor, self.anchor) = (cursor, anchor);
    }

    /// Called when the folder is left.
    pub fn remember_item(&mut self) {
        if self.search.is_some() {
            return;
        }
        let item = self
            .cursor
            .and_then(|row| self.entry(row))
            .map(|e| e.path.clone())
            .filter(|path| self.selected.contains(path));
        match item {
            Some(item) => self.left_at.insert(self.current.clone(), item),
            None => self.left_at.remove(&self.current),
        };
    }

    /// Back or Forward into `folder`: the item that was current there is selected again.
    pub fn return_into(&mut self, folder: PathBuf) -> Task<Msg> {
        let task = self.navigate(folder, false);
        if let Some(item) = self.left_at.get(&self.current) {
            self.locate = vec![item.clone()];
        }
        self.opening = Some(crate::tab::Opening::Return);
        task
    }

    /// Another order of the same items: the current one stays current, and in sight when it is selected.
    pub fn reorder(&mut self, shown: &Shown) {
        self.rebuild_keeping_cursor(shown);
        if self
            .cursor
            .and_then(|row| self.entry(row))
            .is_some_and(|e| self.selected.contains(&e.path))
        {
            self.show_cursor();
        }
    }

    /// Selects those of `paths` that are in this folder once it is listed again, unless the user selected something
    /// else since the operation started.
    fn select_landed(&mut self, paths: &[&Path]) {
        if self.search.is_some() || !self.selected.untouched() {
            return;
        }
        let here: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.parent() == Some(&self.current))
            .map(|p| p.to_path_buf())
            .collect();
        if !here.is_empty() {
            self.locate = here;
        }
    }

    /// Selects the item after `gone` (before them at the end of the list) when nothing else is selected.
    fn select_after(&mut self, gone: &[&Path]) {
        if self.search.is_some() || !gone.iter().any(|p| p.parent() == Some(&self.current)) {
            return;
        }
        let gone: HashSet<&Path> = gone.iter().copied().collect();
        if !self.selected.paths().all(|p| gone.contains(p.as_path())) {
            return;
        }
        let is_gone: Vec<bool> = self.entries().map(|e| gone.contains(e.path.as_path())).collect();
        let next = match is_gone.iter().rposition(|gone| *gone) {
            Some(last) if last + 1 < is_gone.len() => Some(last + 1),
            Some(last) => is_gone.iter().take(last).rposition(|gone| !gone),
            // the folder was already listed again without them, the cursor is where they were
            None => self.cursor,
        };
        self.locate = next
            .and_then(|row| self.entry(row))
            .map(|e| e.path.clone())
            .into_iter()
            .collect();
    }
}

impl FileManager {
    /// Called when an operation starts: what it makes is selected at its end only if no other item was picked meanwhile.
    pub(crate) fn mark_selections(&mut self) {
        for tab in &mut self.tabs {
            tab.selected.mark();
        }
    }

    pub(crate) fn select_results(&mut self, op: &UndoOp, undone: bool) {
        let landed = op.landed(undone);
        let taken = if undone { Vec::new() } else { op.taken() };
        for tab in &mut self.tabs {
            tab.select_after(&taken);
            tab.select_landed(&landed);
        }
    }

    pub(crate) fn select_after_deleted(&mut self, paths: &[PathBuf]) {
        let gone: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        for tab in &mut self.tabs {
            tab.select_after(&gone);
        }
    }
}
