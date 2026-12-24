//! What dropped files do, chosen by the keys held at the release like GTK file managers: Ctrl copies, Shift moves,
//! Ctrl+Shift links, Alt asks with a menu, no key moves on the same device and copies across devices.

use std::path::PathBuf;

use mykrut_core::Op;
use zelazo::{
    app::{Modifiers, Task},
    widgets::MenuItem,
};

use crate::{
    i18n::{tr, trn},
    menu::Action,
    model::{FileManager, MenuState, Msg},
    transfer::ClipboardJob,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOp {
    /// Move on the same device, copy to another.
    Auto,
    Copy,
    Move,
    Link,
    /// A menu at the drop asks which of the others.
    Ask,
}

/// The entries of the menu an Alt drop opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPick {
    CopyHere,
    MoveHere,
    LinkHere,
    Cancel,
}

impl DropPick {
    pub const ALL: [Self; 4] = [Self::CopyHere, Self::MoveHere, Self::LinkHere, Self::Cancel];

    pub(crate) fn item(self) -> MenuItem {
        match self {
            Self::CopyHere => MenuItem::new(tr("Copy here")),
            Self::MoveHere => MenuItem::new(tr("Move here")),
            Self::LinkHere => MenuItem::new(tr("Link here")),
            Self::Cancel => MenuItem::new(tr("Cancel")).divided(),
        }
    }

    fn op(self) -> Option<DropOp> {
        match self {
            Self::CopyHere => Some(DropOp::Copy),
            Self::MoveHere => Some(DropOp::Move),
            Self::LinkHere => Some(DropOp::Link),
            Self::Cancel => None,
        }
    }
}

/// Dragged items waiting for a pick in the menu of an Alt drop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    pub paths: Vec<PathBuf>,
    pub dest: PathBuf,
}

impl DropOp {
    pub fn from_held(held: Modifiers) -> Self {
        if held.alt {
            return Self::Ask;
        }
        match (held.ctrl, held.shift) {
            (true, true) => Self::Link,
            (true, false) => Self::Copy,
            (false, true) => Self::Move,
            (false, false) => Self::Auto,
        }
    }

    /// The label of the ghost that follows the pointer.
    /// The ghost's text for one dragged item, named like Nautilus names a single dragged file.
    pub fn ghost_label_one(self, name: &str) -> String {
        let template = match self {
            Self::Auto => return name.to_owned(),
            Self::Copy => "Copy {name}",
            Self::Move => "Move {name}",
            Self::Link => "Link {name}",
            Self::Ask => "Choose for {name}",
        };
        crate::i18n::trf(template, &[("name", name)])
    }

    pub fn ghost_label(self, count: usize) -> String {
        let n = count as u64;
        match self {
            Self::Auto => crate::tab_status::count_items(count),
            Self::Copy => trn(n, "Copy {n} item", "Copy {n} items", &[]),
            Self::Move => trn(n, "Move {n} item", "Move {n} items", &[]),
            Self::Link => trn(n, "Link {n} item", "Link {n} items", &[]),
            Self::Ask => trn(n, "Choose for {n} item", "Choose for {n} items", &[]),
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
            Self::Ask => trn(
                n,
                "Dragging {n} item: release to choose copy, move or link",
                "Dragging {n} items: release to choose copy, move or link",
                &[],
            ),
        }
    }
}

impl FileManager {
    /// Dragged `paths` released at `at` in the window over folder `dest` with `held` keys.
    pub(crate) fn drop_into(
        &mut self,
        paths: Vec<PathBuf>,
        dest: PathBuf,
        held: Modifiers,
        at: (f32, f32),
    ) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        let choice = DropOp::from_held(held);
        if choice == DropOp::Ask {
            self.menu = Some(MenuState {
                at,
                actions: DropPick::ALL.into_iter().map(Action::Drop).collect(),
                dropped: Some(Dropped { paths, dest }),
                ..MenuState::default()
            });
            return Task::none();
        }
        self.drop_as(paths, dest, choice)
    }

    /// The entry picked in the menu of an Alt drop.
    pub(crate) fn drop_picked(&mut self, pick: DropPick, dropped: Option<Dropped>) -> Task<Msg> {
        match (pick.op(), dropped) {
            (Some(op), Some(Dropped { paths, dest })) => self.drop_as(paths, dest, op),
            _ => Task::none(),
        }
    }

    fn drop_as(&mut self, paths: Vec<PathBuf>, dest: PathBuf, choice: DropOp) -> Task<Msg> {
        if choice == DropOp::Link && !crate::trash_view::contains(&dest) {
            self.mark_selections();
            return links_task(paths, dest);
        }
        if crate::trash_view::contains(&dest) {
            if paths.iter().any(|p| crate::trash_view::contains(p)) {
                return Task::none();
            }
            return Self::trash_paths(paths);
        }
        if paths.iter().any(|p| dest.starts_with(p)) {
            self.status_note = Some(tr("A folder cannot go into itself").to_owned());
            return Task::none();
        }
        if choice != DropOp::Copy && paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            return Task::none();
        }
        let op = match choice {
            DropOp::Copy => Op::Copy,
            DropOp::Move => Op::Move,
            DropOp::Auto | DropOp::Link | DropOp::Ask => {
                return crate::apart::run(dest, move |dest| Msg::DropDecided {
                    op: if crate::place_drop::same_device(&paths, dest) {
                        Op::Move
                    } else {
                        Op::Copy
                    },
                    paths,
                    dest: dest.to_path_buf(),
                });
            }
        };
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
                op: Some(crate::undo_op::UndoOp::Batch(
                    made.into_iter()
                        .map(|path| crate::undo_op::UndoOp::Create { path })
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
