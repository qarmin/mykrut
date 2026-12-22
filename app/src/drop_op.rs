//! What dropped files do, chosen by the keys held at the release like GTK file managers: Ctrl copies, Shift moves,
//! Ctrl+Shift links, no key moves on the same device and copies across devices.

use std::path::PathBuf;

use mykrut_core::Op;
use zelazo::app::{Modifiers, Task};

use crate::{
    i18n::{tr, trn},
    model::{FileManager, Msg},
    transfer::ClipboardJob,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOp {
    /// Move on the same device, copy to another.
    Auto,
    Copy,
    Move,
    Link,
}

impl DropOp {
    pub fn from_held(held: Modifiers) -> Self {
        match (held.ctrl, held.shift) {
            (true, true) => Self::Link,
            (true, false) => Self::Copy,
            (false, true) => Self::Move,
            (false, false) => Self::Auto,
        }
    }

    /// The label of the ghost that follows the pointer.
    pub fn ghost_label(self, count: usize) -> String {
        let n = count as u64;
        match self {
            Self::Auto => crate::tab::count_items(count),
            Self::Copy => trn(n, "Copy {n} item", "Copy {n} items", &[]),
            Self::Move => trn(n, "Move {n} item", "Move {n} items", &[]),
            Self::Link => trn(n, "Link {n} item", "Link {n} items", &[]),
        }
    }

    /// The status line while `count` items are dragged with this choice.
    pub fn note(self, count: usize) -> String {
        let n = count as u64;
        match self {
            Self::Auto => trn(
                n,
                "Dragging {n} item: release on a folder, the other pane or a sidebar place",
                "Dragging {n} items: release on a folder, the other pane or a sidebar place",
                &[],
            ),
            Self::Copy => trn(
                n,
                "Copying {n} item: release where it goes",
                "Copying {n} items: release where they go",
                &[],
            ),
            Self::Move => trn(
                n,
                "Moving {n} item: release where it goes",
                "Moving {n} items: release where they go",
                &[],
            ),
            Self::Link => trn(
                n,
                "Linking {n} item: release where the link goes",
                "Linking {n} items: release where the links go",
                &[],
            ),
        }
    }
}

impl FileManager {
    /// Dragged `paths` released over folder `dest` with `held` keys.
    pub(crate) fn drop_into(&mut self, paths: Vec<PathBuf>, dest: PathBuf, held: Modifiers) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        let choice = DropOp::from_held(held);
        if choice == DropOp::Link {
            return links_task(paths, dest);
        }
        if mykrut_core::trash_io::trash_files_dir().as_ref() == Some(&dest) {
            return Self::trash_paths(paths);
        }
        if paths.iter().any(|p| dest.starts_with(p)) {
            self.status_note = Some(tr("A folder cannot go into itself").to_owned());
            return Task::none();
        }
        if choice != DropOp::Copy && paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            return Task::none();
        }
        let moves = match choice {
            DropOp::Copy => false,
            DropOp::Move => true,
            DropOp::Auto | DropOp::Link => crate::place_drop::same_device(&paths, &dest),
        };
        let op = if moves { Op::Move } else { Op::Copy };
        self.begin_transfer_to(ClipboardJob { paths, op }, dest);
        Task::none()
    }
}

/// Symbolic links to `targets` made in `dir`, undoable as one step.
pub(crate) fn links_task(targets: Vec<PathBuf>, dir: PathBuf) -> Task<Msg> {
    Task::run(move || {
        if let Err(e) = crate::mock_chaos::gate("link") {
            return Msg::Finished(Err(e));
        }
        match crate::make_link::make_links(&targets, &dir) {
            Ok(made) => Msg::Done {
                note: trn(made.len() as u64, "Created {n} link", "Created {n} links", &[]),
                op: Some(crate::undo::UndoOp::Batch(
                    made.into_iter()
                        .map(|path| crate::undo::UndoOp::Create { path })
                        .collect(),
                )),
            },
            Err(e) => Msg::Finished(Err(e)),
        }
    })
}

#[cfg(test)]
mod tests {
    use zelazo::app::Modifiers;

    use super::DropOp;

    #[test]
    fn ctrl_copies_shift_moves_both_link_and_no_key_decides_by_device() {
        assert_eq!(DropOp::from_held(Modifiers::default()), DropOp::Auto);
        assert_eq!(DropOp::from_held(Modifiers::CTRL), DropOp::Copy);
        assert_eq!(DropOp::from_held(Modifiers::SHIFT), DropOp::Move);
        assert_eq!(
            DropOp::from_held(Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::default()
            }),
            DropOp::Link
        );
    }
}
