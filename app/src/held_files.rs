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
    /// The files as the system clipboard names them; those of `job` may have been renamed or moved since.
    given: Vec<PathBuf>,
}

impl HeldFiles {
    pub fn hold(&mut self, job: ClipboardJob) {
        self.cut = match job.op {
            Op::Move => job.paths.iter().cloned().collect(),
            Op::Copy => HashSet::new(),
        };
        self.given.clone_from(&job.paths);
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
        let mut lines = text.lines();
        self.is_some()
            && self
                .given
                .iter()
                .all(|path| lines.next().is_some_and(|line| path.as_os_str() == line))
            && lines.next().is_none()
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
        if !files.is_empty() && self.is_some() && self.given != files {
            self.clear();
        }
    }

    /// `files` of the system clipboard where they are now, if they are the ones held here.
    pub fn now_at(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        match &self.job {
            Some(job) if self.given == files => job.paths.clone(),
            _ => files,
        }
    }

    /// The files were renamed or moved in some other way than by a paste.
    pub fn follow(&mut self, relocate: impl Fn(&Path) -> Option<PathBuf>) {
        let Some(job) = &mut self.job else {
            return;
        };
        for path in &mut job.paths {
            let Some(new) = relocate(path) else {
                continue;
            };
            if self.cut.remove(path) {
                self.cut.insert(new.clone());
            }
            *path = new;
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
    fn held_files_are_found_where_they_were_moved_to() {
        let mut held = HeldFiles::default();
        let given = vec![PathBuf::from("/a"), "/b".into()];
        held.hold(job(Op::Move, &["/a", "/b"]));
        held.follow(|path| (path == "/b").then(|| "/c".into()));
        held.compare_with_system(&given);
        assert!(held.is_cut(Path::new("/c")) && !held.is_cut(Path::new("/b")));
        assert_eq!(held.now_at(given), [PathBuf::from("/a"), "/c".into()]);
        assert_eq!(held.now_at(vec!["/x".into()]), [PathBuf::from("/x")]);
        assert!(held.is_text_of_held("/a\n/b"));
    }
}
