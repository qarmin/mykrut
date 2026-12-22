use std::sync::Arc;

use mykrut_core::{FileEntry, disk_space::DiskSpace};
use tracing::warn;
use zelazo::app::Task;

use crate::{
    listing::{Sort, SortKey},
    model::{Dialog, FileManager, Msg},
};

impl FileManager {
    fn is_bookmarked(&self, path: &std::path::Path) -> bool {
        let text = path.display().to_string();
        self.bookmarks.entries.iter().any(|b| b.path == text)
    }

    /// The head and then the middle chunks of a big folder while the rest is still being read; ignored once the listing is complete.
    pub(crate) fn listed_chunk(&mut self, tab: u64, token: u64, entries: Arc<Vec<FileEntry>>) -> Task<Msg> {
        let shown = self.shown();
        let Some(target) = self
            .tabs
            .iter_mut()
            .find(|t| t.id == tab && t.listing_token == token && t.loading && t.search.is_none())
        else {
            return Task::none();
        };
        target.sort = sort_of(&self.folder_sorts, self.default_sort, &target.current);
        target.mode = self
            .folder_views
            .get(&target.current)
            .copied()
            .unwrap_or(self.default_view);
        let entries = Arc::unwrap_or_clone(entries);
        if target.partial {
            target.append(entries, &shown);
        } else {
            target.all = entries;
            target.folded.clear();
            target.rebuild(&shown);
        }
        target.partial = true;
        self.pump_thumbnails()
    }

    pub(crate) fn listed(
        &mut self,
        tab: u64,
        token: u64,
        result: Result<Arc<Vec<FileEntry>>, String>,
        free_space: Option<DiskSpace>,
    ) -> Task<Msg> {
        let shown = self.shown();
        let Some(target) = self.tabs.iter_mut().find(|t| t.id == tab && t.listing_token == token) else {
            return Task::none();
        };
        let mut failed_folder = None;
        let was_partial = std::mem::take(&mut target.partial);
        target.loading = false;
        target.free_space = free_space;
        match result {
            Ok(entries) => {
                target.error = None;
                let listing = Arc::unwrap_or_clone(entries);
                if let Some(search) = &mut target.search {
                    search.stash = listing;
                } else {
                    let tail_from = (was_partial && !target.in_trash())
                        .then(|| streamed_prefix(&target.all, &listing, target.sort.key))
                        .flatten();
                    target.all = listing;
                    target.sort = sort_of(&self.folder_sorts, self.default_sort, &target.current);
                    target.mode = self
                        .folder_views
                        .get(&target.current)
                        .copied()
                        .unwrap_or(self.default_view);
                    target.origins = if target.in_trash() {
                        Arc::new(crate::trash_view::origins(&target.all))
                    } else {
                        Arc::default()
                    };
                    match tail_from {
                        Some(from) => target.merge_from(from, &shown),
                        None => target.rebuild(&shown),
                    }
                    target.folded = Vec::new();
                    target.select_located();
                }
            }
            Err(e) => {
                warn!(error = %e, "listing failed");
                target.clear_listing();
                target.error = Some(e);
                failed_folder = Some(target.current.clone());
            }
        }
        if let Some(folder) = failed_folder.filter(|f| !f.exists() && self.is_bookmarked(f)) {
            self.start_dialog(Dialog::MissingBookmark(folder), String::new());
        }
        self.sync_watch();
        let relist = self
            .tabs
            .iter()
            .position(|t| t.id == tab)
            .map_or_else(Task::none, |ti| self.relist_expanded(ti));
        Task::batch([self.pump_thumbnails(), relist])
    }
}

/// How many entries of `full` are the streamed `chunks` unchanged, so only the rest has to be merged into their order;
/// None when the listing changed under them (a sniffed type matters only to the Type sort).
fn streamed_prefix(chunks: &[FileEntry], full: &[FileEntry], key: SortKey) -> Option<usize> {
    let head = full.get(..chunks.len())?;
    head.iter()
        .zip(chunks)
        .all(|(a, b)| a.path == b.path && (key != SortKey::Kind || a.mime == b.mime))
        .then_some(chunks.len())
}

fn sort_of(
    folders: &std::collections::HashMap<std::path::PathBuf, Sort>,
    default: Sort,
    folder: &std::path::Path,
) -> Sort {
    folders.get(folder).copied().unwrap_or(default)
}
