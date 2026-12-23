//! The files put aside by Copy or Cut, and how a cut one looks until it is pasted.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mykrut_core::Op;
use zelazo::{
    app::{Element, Task},
    ir::{Align, Dimension, Edges, Justify, LayoutStyle, Position, Role, Size, Style, Token, tokens::color},
};

use crate::{
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    transfer::ClipboardJob,
};

/// Percent of opacity left to an item that waits to be moved.
const CUT_OPACITY: u8 = 50;
const BADGE: f32 = 22.0;
const BADGE_ICON: u32 = 14;
const BADGE_INSET: f32 = 4.0;

#[derive(Default)]
pub struct HeldFiles {
    job: Option<ClipboardJob>,
    cut: HashSet<PathBuf>,
}

impl HeldFiles {
    pub fn hold(&mut self, job: ClipboardJob) {
        self.cut = match job.op {
            Op::Move => job.paths.iter().cloned().collect(),
            Op::Copy => HashSet::new(),
        };
        self.job = Some(job);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_some(&self) -> bool {
        self.job.is_some()
    }

    #[cfg(test)]
    pub fn is_none(&self) -> bool {
        self.job.is_none()
    }

    pub fn is_cut(&self, path: &Path) -> bool {
        self.cut.contains(path)
    }

    /// `text` is what copied files are on the clipboard as text: their paths, one per line.
    pub fn is_text_of_held(&self, text: &str) -> bool {
        self.job.as_ref().is_some_and(|job| {
            let mut lines = text.lines();
            job.paths
                .iter()
                .all(|path| lines.next().is_some_and(|line| path.as_os_str() == line))
                && lines.next().is_none()
        })
    }

    /// Copied and cut files alike: linking to them leaves them where they are.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.job.as_ref().map_or_else(Vec::new, |job| job.paths.clone())
    }

    /// What to paste now; a cut is pasted once, the files are gone from where it points.
    pub fn take_for_paste(&mut self) -> Option<ClipboardJob> {
        if self.cut.is_empty() {
            self.job.clone()
        } else {
            self.cut.clear();
            self.job.take()
        }
    }

    /// The system clipboard holds `files`: other ones mean that a program copied something after us.
    pub fn compare_with_system(&mut self, files: &[PathBuf]) {
        if !files.is_empty() && self.job.as_ref().is_some_and(|job| job.paths != files) {
            self.clear();
        }
    }

    /// `moved` left their places in some other way than a paste.
    pub fn forget_moved<'a>(&mut self, mut moved: impl Iterator<Item = &'a PathBuf>) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| moved.any(|path| job.paths.contains(path)))
        {
            self.clear();
        }
    }
}

impl FileManager {
    /// A cut shows on the items, so it is checked whenever the window comes back: another program may have copied
    /// something since.
    pub(crate) fn recheck_cut(&self) -> Task<Msg> {
        if self.clipboard.cut.is_empty() || crate::mock::is_mock() {
            return Task::none();
        }
        Task::read_clipboard_files(|clipboard| Msg::ClipboardSeen(clipboard.files))
    }
}

/// `element` paler when it belongs to a cut item.
pub fn dimmed(element: Element<Msg>, cut: bool) -> Element<Msg> {
    if !cut {
        return element;
    }
    element.map_node(|mut node| {
        node.style.effects.opacity = Some(CUT_OPACITY);
        node
    })
}

/// Scissors in the corner of the picture of a cut item, where paleness alone is easy to miss.
pub fn cut_badge(key: String) -> Element<Msg> {
    let glyph = icons::mono(format!("{key}-icon"), "cut", BADGE_ICON).map_node(|mut node| {
        node.style.foreground = Some(Token::new(color::ON_ACCENT));
        node
    });
    Element::new(key, Role::Image)
        .named(tr("Cut"))
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(BADGE_INSET),
                left: Some(BADGE_INSET),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px(BADGE),
                height: Dimension::Px(BADGE),
            },
            align_items: Align::Center,
            justify: Justify::Center,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(color::ACCENT)),
            radius: Some(Token::new(zelazo::ir::tokens::radius::SM)),
            ..Style::default()
        })
        .child(glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(op: Op, paths: &[&str]) -> ClipboardJob {
        ClipboardJob {
            paths: paths.iter().map(PathBuf::from).collect(),
            op,
        }
    }

    #[test]
    fn a_copy_is_pasted_many_times_and_a_cut_once() {
        let mut held = HeldFiles::default();
        held.hold(job(Op::Copy, &["/a"]));
        assert!(!held.is_cut(Path::new("/a")));
        assert!(held.take_for_paste().is_some() && held.take_for_paste().is_some());
        held.hold(job(Op::Move, &["/a"]));
        assert!(held.is_cut(Path::new("/a")));
        assert!(held.take_for_paste().is_some() && held.is_none());
        assert!(!held.is_cut(Path::new("/a")));
    }

    #[test]
    fn files_copied_elsewhere_replace_the_held_ones_and_an_empty_answer_does_not() {
        let mut held = HeldFiles::default();
        held.hold(job(Op::Move, &["/a"]));
        held.compare_with_system(&[]);
        held.compare_with_system(&["/a".into()]);
        assert!(held.is_some());
        held.compare_with_system(&["/b".into()]);
        assert!(held.is_none());
    }

    #[test]
    fn a_move_of_other_files_leaves_the_held_ones() {
        let mut held = HeldFiles::default();
        held.hold(job(Op::Copy, &["/a", "/b"]));
        held.forget_moved(["/c".into()].iter());
        assert!(held.is_some());
        held.forget_moved(["/b".into()].iter());
        assert!(held.is_none());
    }
}
