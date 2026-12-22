//! The Trash view: the home can's folder, with the items of the cans on other mounted volumes listed beside them.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use mykrut_core::{FileEntry, LocalFs, trash_io};
use tracing::warn;
use zelazo::{app::Element, ir::LayoutStyle};

use crate::{
    i18n::tr,
    list_view::{column_layout, list_text_style},
    model::{FileManager, Msg},
};

/// Width of the "Original location" column of the trash, and how many items get one (each is a file read).
const ORIGIN_WIDTH: f32 = 200.0;
const MAX_ORIGINS: usize = 5000;

/// The `files/` folders of the other volumes' cans when `path` is the home trash. None in the mock sandbox and in
/// tests: both must never list the real trashed files of mounted volumes.
fn volume_dirs(path: &Path) -> Vec<PathBuf> {
    if cfg!(test) || crate::mock::is_mock() {
        return Vec::new();
    }
    others(
        path,
        trash_io::trash_files_dir().as_deref(),
        trash_io::trash_files_dirs(),
    )
}

fn others(path: &Path, home: Option<&Path>, all: Vec<PathBuf>) -> Vec<PathBuf> {
    if home != Some(path) {
        return Vec::new();
    }
    all.into_iter().filter(|dir| dir != path).collect()
}

/// Items of the other volumes' cans, with their deletion times, to append to the listing of `path`.
pub fn volume_entries(path: &Path) -> Vec<FileEntry> {
    list_all(volume_dirs(path))
}

fn list_all(dirs: Vec<PathBuf>) -> Vec<FileEntry> {
    let mut entries = Vec::new();
    for dir in dirs {
        match LocalFs::list_sync(&dir) {
            Ok(list) => entries.extend(list),
            Err(e) => warn!(dir = %dir.display(), error = %e, "could not list a trash can"),
        }
    }
    trash_io::apply_deletion_times(&mut entries);
    entries
}

/// Whether `path` is the home trash or a folder inside any can (a trashed folder opened from a volume's can).
pub fn contains(path: &Path) -> bool {
    trash_io::trash_files_dir().is_some_and(|t| path.starts_with(t)) || trash_io::is_in_trash(path)
}

/// The trash can as the Trash place shows it, not a folder inside it.
pub fn is_root(path: &Path) -> bool {
    trash_io::trash_files_dir().is_some_and(|t| path == t)
}

/// Where each trashed item of `entries` came from, for the "Original location" column.
pub fn origins(entries: &[FileEntry]) -> HashMap<PathBuf, PathBuf> {
    entries
        .iter()
        .take(MAX_ORIGINS)
        .filter_map(|e| trash_io::original_path_for(&e.path).ok().map(|o| (e.path.clone(), o)))
        .collect()
}

/// The folder an item was trashed from, the home folder written as `~`.
fn origin_text(original: &Path, home: Option<&Path>) -> String {
    let folder = original.parent().unwrap_or(original);
    match home.and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

impl FileManager {
    /// The trash shows where its items came from, as Nautilus and Nemo do; a split pane has no room for it.
    fn shows_origins(&self, ti: usize) -> bool {
        self.split.is_none() && !self.tab_at(ti).origins.is_empty()
    }

    pub(crate) fn origin_header(&self, ti: usize) -> Option<Element<Msg>> {
        self.shows_origins(ti).then(|| {
            Element::text(format!("t{ti}-colhead-origin"), tr("Original location"))
                .layout(LayoutStyle {
                    align_items: zelazo::ir::Align::Center,
                    ..column_layout(ORIGIN_WIDTH * self.list_zoom())
                })
                .style(list_text_style())
        })
    }

    pub(crate) fn origin_cell(&self, ti: usize, index: usize, entry: &FileEntry) -> Option<Element<Msg>> {
        if !self.shows_origins(ti) {
            return None;
        }
        let text = self
            .tab_at(ti)
            .origins
            .get(&entry.path)
            .map_or_else(String::new, |o| origin_text(o, dirs::home_dir().as_deref()));
        Some(
            Element::text(format!("t{ti}-row-{index}-origin"), text)
                .layout(LayoutStyle {
                    align_items: zelazo::ir::Align::Center,
                    ..column_layout(ORIGIN_WIDTH * self.list_zoom())
                })
                .style(list_text_style()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_is_the_folder_with_home_as_a_tilde() {
        let home = Some(Path::new("/home/u"));
        assert_eq!(origin_text(Path::new("/home/u/Documents/a.txt"), home), "~/Documents");
        assert_eq!(origin_text(Path::new("/home/u/a.txt"), home), "~");
        assert_eq!(origin_text(Path::new("/media/usb/b.txt"), home), "/media/usb");
    }

    #[test]
    fn only_the_home_trash_gathers_the_other_cans() {
        let home = Path::new("/h/.local/share/Trash/files");
        let all = vec![home.to_path_buf(), PathBuf::from("/media/usb/.Trash-1000/files")];
        assert_eq!(
            others(home, Some(home), all.clone()),
            vec![PathBuf::from("/media/usb/.Trash-1000/files")]
        );
        assert!(others(Path::new("/h/Documents"), Some(home), all.clone()).is_empty());
        assert!(others(home, None, all).is_empty());
    }

    #[test]
    fn items_of_every_can_are_listed_and_a_missing_can_is_skipped() {
        let root = crate::tests::test_root().join(format!("trash-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (one, two) = (root.join("one/files"), root.join("two/files"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        std::fs::write(one.join("a"), "").unwrap();
        std::fs::write(two.join("b"), "").unwrap();
        let mut names: Vec<String> = list_all(vec![one, root.join("gone/files"), two])
            .into_iter()
            .map(|e| e.name().to_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["a", "b"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
