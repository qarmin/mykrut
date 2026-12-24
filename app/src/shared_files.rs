//! Bookmarks, servers, stars, pins and folder looks changed in another window show up in this one.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    config_file::Stamps,
    i18n::trf,
    model::{FileManager, Msg},
    path_set::{self, PathSet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shared {
    Bookmarks,
    /// Of Nemo and the GTK file dialogs.
    GtkBookmarks,
    Servers,
    Starred,
    Pinned,
    Colors,
    Pictures,
}

impl Shared {
    const ALL: [Self; 7] = [
        Self::Bookmarks,
        Self::GtkBookmarks,
        Self::Servers,
        Self::Starred,
        Self::Pinned,
        Self::Colors,
        Self::Pictures,
    ];

    fn file(self) -> Option<PathBuf> {
        match self {
            Self::Bookmarks => crate::bookmarks::file(),
            Self::GtkBookmarks => crate::gtk_bookmarks::file(),
            Self::Servers => crate::servers::file(),
            Self::Starred => path_set::file(crate::starred::FILE_NAME),
            Self::Pinned => path_set::file(crate::pinned::FILE_NAME),
            Self::Colors => crate::folder_color::file(),
            Self::Pictures => crate::folder_picture::file(),
        }
    }
}

fn changed(stamps: &mut Stamps) -> Vec<Shared> {
    let changed = |shared: &Shared| shared.file().is_some_and(|file| stamps.changed(&file));
    Shared::ALL.into_iter().filter(changed).collect()
}

/// The files as this window just read them.
pub fn stamps() -> Stamps {
    let mut stamps = Stamps::default();
    changed(&mut stamps);
    stamps
}

/// Tells once about files that could not be read; `None` when all could.
pub fn broken_files_text() -> Option<String> {
    let copies = crate::config_file::take_set_aside(&crate::bookmarks::config_dir()?);
    let names: Vec<String> = copies.iter().map(|copy| copy.display().to_string()).collect();
    (!names.is_empty()).then(|| {
        trf(
            "A settings file could not be read, so mykrut starts without it. It was kept as {files}",
            &[("files", &names.join(", "))],
        )
    })
}

impl FileManager {
    /// Takes over what another window wrote; `None` when nothing changed.
    pub(crate) fn reread_shared(&mut self) -> Option<Task<Msg>> {
        let files = changed(&mut self.shared_stamps);
        if files.is_empty() {
            return None;
        }
        for file in files {
            match file {
                Shared::Bookmarks => self.bookmarks = crate::bookmarks::load(),
                Shared::GtkBookmarks => self.gtk_bookmarks = crate::gtk_bookmarks::load(),
                Shared::Servers => self.servers = crate::servers::load(),
                Shared::Starred => self.starred = PathSet::load(crate::starred::FILE_NAME),
                Shared::Pinned => self.pinned = PathSet::load(crate::pinned::FILE_NAME),
                Shared::Colors => self.folder_colors = crate::folder_color::load(),
                Shared::Pictures => self.folder_pictures = crate::folder_picture::load(),
            }
        }
        let shown = self.shown();
        for tab in &mut self.tabs {
            tab.rebuild_keeping_cursor(&shown);
        }
        Some(self.pump_thumbnails())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        model::Msg,
        tests::{fixture, harness},
    };

    #[test]
    fn a_bookmark_made_in_another_window_shows_up_and_survives_one_made_here() {
        let dir = fixture("two-windows");
        let mut h = harness(&dir);
        let file = crate::bookmarks::file().unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[[bookmark]]\nname = \"Other\"\npath = \"/other\"\n").unwrap();
        h.send(Msg::AddBookmark);
        let paths = || -> Vec<String> {
            let saved = crate::config_file::peek::<crate::bookmarks::BookmarkStore>(&file);
            saved.entries.into_iter().map(|e| e.path).collect()
        };
        assert_eq!(paths(), ["/other", dir.to_str().unwrap()]);
        h.send(Msg::WindowTick);
        assert_eq!(h.app().bookmarks.entries.len(), 2);
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_file_is_named_at_the_start() {
        let dir = fixture("broken-start");
        crate::tests::isolate_cache();
        let file = crate::bookmarks::file().unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[[bookmark]\n").unwrap();
        let mut h = harness(&dir);
        h.send(Msg::WindowTick);
        let error = h.app().error.clone().unwrap_or_default();
        assert!(error.contains("bookmarks.toml") && error.contains("broken"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
