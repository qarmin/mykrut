//! What the status bar says about a tab, and the counts of folders and files in words.

use std::{fmt::Write as _, path::Path};

use crate::{
    format_util::short_name,
    i18n::{trf, trn},
    selection::COUNTED_FOLDERS,
    tab::Tab,
};

/// Characters of the name of the selected item, so its size after it is always seen.
const NAME_CHARS: usize = 50;

impl Tab {
    /// What is selected, files apart from folders; folders also say how many items they hold, for up to
    /// `COUNTED_FOLDERS` of them (each one is a directory read).
    fn selection_summary(&self) -> Option<String> {
        use crate::format_util::human_size;
        if self.selected.is_empty() {
            return None;
        }
        let dirs = self.selected.folder_count();
        let files = self.selected.len() - dirs;
        let bytes = human_size(self.selected.bytes());
        let counted = Some(dirs).filter(|n| *n <= COUNTED_FOLDERS);
        let inside = counted
            .and_then(|_| self.selected.items_in_folders())
            .map(|count| trn(count as u64, "containing {n} item", "containing {n} items", &[]));
        let name = |path: &Path| {
            path.file_name()
                .map_or_else(String::new, |n| short_name(&n.to_string_lossy(), NAME_CHARS))
        };
        let selected = |what: &str| trf("{what} selected", &[("what", what)]);
        let text = match (self.selected.single(), dirs, files) {
            (Some((path, picked)), _, _) if !picked.dir => format!("{} ({bytes})", selected(&name(path))),
            (Some((path, _)), _, _) => match inside {
                Some(inside) => format!("{} ({inside})", selected(&name(path))),
                None => selected(&name(path)),
            },
            (None, dirs, 0) => {
                let head = selected(&count_folders(dirs));
                inside.map_or(head.clone(), |inside| format!("{head} ({inside})"))
            }
            (None, 0, files) => format!("{} ({bytes})", selected(&count_files(files))),
            (None, dirs, files) => {
                let head = selected(&count_folders(dirs));
                let head = inside.map_or(head.clone(), |inside| format!("{head} ({inside})"));
                format!("{head}, {} ({bytes})", count_files(files))
            }
        };
        Some(text)
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.text.clone();
        }
        if self.loading && self.quiet.is_none() {
            let folder = self.current.display().to_string();
            if self.partial {
                return trn(
                    self.all.len() as u64,
                    "Loading {folder} ({n} item so far)...",
                    "Loading {folder} ({n} items so far)...",
                    &[("folder", &folder)],
                );
            }
            return trf("Loading {folder}...", &[("folder", &folder)]);
        }
        if self.search.as_ref().is_some_and(|search| search.searching) {
            return trn(
                self.len() as u64,
                "searching... {n} found",
                "searching... {n} found",
                &[],
            );
        }
        let folders = self.folders;
        let files = self.len() - folders;
        let mut text = if self.search.as_ref().is_some_and(|search| search.more) {
            let n = self.len().to_string();
            trf("the first {n} results, there are more", &[("n", &n)])
        } else {
            count_contents(folders, files)
        };
        if let Some(summary) = self.selection_summary() {
            let _ = write!(text, " | {summary}");
        }
        text
    }
}

/// "2 folders, 5 files", leaving out what there is none of.
pub fn count_contents(folders: usize, files: usize) -> String {
    match (folders, files) {
        (0, 0) => count_items(0),
        (0, files) => count_files(files),
        (folders, 0) => count_folders(folders),
        (folders, files) => format!("{}, {}", count_folders(folders), count_files(files)),
    }
}

pub fn count_folders(n: usize) -> String {
    trn(n as u64, "{n} folder", "{n} folders", &[])
}

pub fn count_files(n: usize) -> String {
    trn(n as u64, "{n} file", "{n} files", &[])
}

pub fn count_items(n: usize) -> String {
    trn(n as u64, "{n} item", "{n} items", &[])
}
