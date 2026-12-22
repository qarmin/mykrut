//! Files dragged onto a sidebar entry go into its folder (moved on the same device, copied otherwise); onto Trash
//! they are trashed, as in Nautilus, Nemo and cosmic-files.

use std::path::{Path, PathBuf};

use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Task},
    ir::{Token, tokens::color},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    transfer::ClipboardJob,
};

/// The files are on the same device as `dest`, so dropping them there moves instead of copying.
pub(crate) fn same_device(paths: &[PathBuf], dest: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    paths.first().is_some_and(|path| dev(path) == dev(dest))
}

/// The accent border of a drop target while dragged files are over it.
pub(crate) fn landing_border(entry: Element<Msg>, landing: bool) -> Element<Msg> {
    entry.map_node(|mut n| {
        if landing {
            n.style.border = Some(Token::new(color::ACCENT));
        }
        n
    })
}

impl FileManager {
    pub(crate) fn place_hover(&mut self, path: &Path, over: bool) {
        if over && self.drag_files {
            self.drop_place = Some(path.to_path_buf());
        } else if self.drop_place.as_deref() == Some(path) {
            self.drop_place = None;
        }
    }

    /// A sidebar entry with a folder takes dragged files and shows an accent border while they are over it.
    pub(crate) fn drop_spot(&self, entry: Element<Msg>, path: &Path) -> Element<Msg> {
        let landing = self.drag_files && self.drop_place.as_deref() == Some(path);
        let path = path.to_path_buf();
        landing_border(entry, landing).on_hover(move |over| Msg::PlaceHover {
            path: path.clone(),
            over,
        })
    }

    pub(crate) fn drop_on_place(&mut self, paths: Vec<PathBuf>, dest: PathBuf) -> Task<Msg> {
        if paths.is_empty() {
            return Task::none();
        }
        if mykrut_core::trash_io::trash_files_dir().as_ref() == Some(&dest) {
            return Self::trash_paths(paths);
        }
        if paths.iter().any(|p| dest.starts_with(p)) {
            self.status_note = Some(tr("A folder cannot go into itself").to_owned());
            return Task::none();
        }
        if paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            return Task::none();
        }
        let op = if same_device(&paths, &dest) { Op::Move } else { Op::Copy };
        self.begin_transfer_to(ClipboardJob { paths, op }, dest);
        Task::none()
    }
}
