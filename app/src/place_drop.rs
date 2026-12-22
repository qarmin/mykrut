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

/// The drop row below the bookmarks that bookmarks dragged folders (Nautilus "New bookmark").
pub const NEW_BOOKMARK_KEY: &str = "bookmark-new-drop";

impl FileManager {
    /// Folders are being dragged, so the sidebar offers to bookmark them.
    pub(crate) fn dragging_folders(&self) -> bool {
        self.drag_files && self.drag_folders && self.drag_ghost.is_some()
    }

    /// The "New bookmark" row shown while folders are dragged; dropping them there bookmarks every folder.
    pub(crate) fn new_bookmark_slot(&self, cx: &zelazo::app::ViewCx) -> Element<Msg> {
        let slot = zelazo::widgets::button(cx, NEW_BOOKMARK_KEY, tr("New bookmark"))
            .ghost()
            .align(zelazo::ir::TextAlign::Start)
            .with_icon(crate::icons::themed(format!("{NEW_BOOKMARK_KEY}-icon"), "folder", 18))
            .on_press(Msg::Nop);
        landing_border(slot, self.drop_bookmark).on_hover(Msg::BookmarkSlotHover)
    }

    pub(crate) fn bookmark_slot_hover(&mut self, over: bool) {
        self.drop_bookmark = over && self.dragging_folders();
    }

    /// Dragged items dropped on the "New bookmark" row: the folders among them become bookmarks.
    pub(crate) fn bookmark_dropped(&mut self, paths: &[PathBuf]) {
        let folders: Vec<&PathBuf> = paths.iter().filter(|p| p.is_dir()).collect();
        for folder in &folders {
            self.bookmark_folder(folder);
        }
        if folders.len() > 1 {
            self.status_note = Some(crate::i18n::trn(
                folders.len() as u64,
                "Bookmarked {n} folder",
                "Bookmarked {n} folders",
                &[],
            ));
        }
    }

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
