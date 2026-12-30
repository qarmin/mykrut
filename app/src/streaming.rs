use std::{path::Path, sync::Arc};

use mykrut_core::{FileEntry, disk_space::DiskSpace, local_fs::Streamed};
use tracing::warn;
use zelazo::app::Task;

use crate::{
    devices::Device,
    errors::ListingFailure,
    listing::SortKey,
    model::{Dialog, FileManager, Msg},
};

/// The usage strip of the device `folder` is on follows the listing of that folder.
fn update_usage(devices: &mut [Device], folder: &Path, space: DiskSpace) {
    let holder = devices
        .iter_mut()
        .filter(|d| d.space.is_some() && d.mount.as_deref().is_some_and(|m| folder.starts_with(m)))
        .max_by_key(|d| d.mount.as_deref().map(|m| m.components().count()));
    if let Some(device) = holder {
        device.space = Some(space);
    }
}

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
            .find(|t| t.id == tab && t.listing_token == token && t.loading)
        else {
            return Task::none();
        };
        let entries = Arc::unwrap_or_clone(entries);
        if let Some(held) = &mut target.quiet {
            held.extend(entries);
            return Task::none();
        }
        // the final listing brings only what follows the chunks, so a search opened meanwhile keeps them
        if let Some(search) = &mut target.search {
            if target.partial {
                search.stash.extend(entries);
            } else {
                search.stash = entries;
            }
        } else if target.partial {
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
        result: Result<Arc<Streamed>, ListingFailure>,
        free_space: Option<DiskSpace>,
    ) -> Task<Msg> {
        let shown = self.shown();
        let Some(target) = self.tabs.iter_mut().find(|t| t.id == tab && t.listing_token == token) else {
            return Task::none();
        };
        let mut gone_folder = None;
        let spot = target.spot();
        let quiet = target.quiet.take();
        let was_shown = quiet.is_some();
        let was_partial = std::mem::take(&mut target.partial);
        target.loading = false;
        target.free_space = free_space;
        if let Some(space) = free_space {
            update_usage(&mut self.devices, &target.current, space);
        }
        match result {
            Ok(listed) => {
                target.error = None;
                let Streamed {
                    entries: tail,
                    after_chunks,
                } = Arc::unwrap_or_clone(listed);
                if let Some(search) = &mut target.search {
                    let head = quiet.unwrap_or_else(|| std::mem::take(&mut search.stash));
                    search.stash = after_chunks_of(head, tail, after_chunks);
                } else {
                    // folder counts that arrived between two chunks leave an order that nothing can be merged into
                    let counts_moved = target.sort.key == SortKey::Size;
                    let tail_from = if !was_partial || target.in_trash() || quiet.is_some() || counts_moved {
                        None
                    } else if after_chunks {
                        Some(target.all.len())
                    } else {
                        streamed_prefix(&target.all, &tail, target.sort.key)
                    };
                    let children = if was_shown { target.take_children() } else { Vec::new() };
                    let head = quiet.unwrap_or_else(|| std::mem::take(&mut target.all));
                    target.all = after_chunks_of(head, tail, after_chunks);
                    target.all.extend(children);
                    target.origins = if target.in_trash() {
                        Arc::new(crate::trash_view::origins(&target.all))
                    } else {
                        Arc::default()
                    };
                    if let Some(from) = tail_from {
                        target.merge_from(from, &shown);
                    } else {
                        target.rebuild(&shown);
                        target.return_to(spot);
                    }
                    target.folded = Vec::new();
                    target.select_located();
                    target.resume_scroll();
                }
            }
            Err(ListingFailure {
                gone_from: Some(above), ..
            }) if was_shown => {
                let gone = crate::tab::folder_title(&target.current);
                let task = target.navigate(above, false);
                self.status_note = Some(crate::i18n::trf(
                    "The folder \"{name}\" was removed or renamed",
                    &[("name", &gone)],
                ));
                return task;
            }
            Err(e) => {
                warn!(error = %e.text, "listing failed");
                target.clear_listing();
                gone_folder = e.gone_from.is_some().then(|| target.current.clone());
                target.error = Some(e);
            }
        }
        if let Some(folder) = gone_folder.filter(|folder| self.is_bookmarked(folder)) {
            self.start_dialog(Dialog::MissingBookmark(folder), String::new());
        }
        let missed = self.missed_change(tab);
        let relist = self
            .tabs
            .iter()
            .position(|t| t.id == tab)
            .map_or_else(Task::none, |ti| self.relist_expanded(ti));
        Task::batch([self.pump_thumbnails(), relist, missed])
    }
}

/// The complete listing: `tail` after the streamed `chunks` when it brings only what follows them.
fn after_chunks_of(mut chunks: Vec<FileEntry>, tail: Vec<FileEntry>, after_chunks: bool) -> Vec<FileEntry> {
    if !after_chunks {
        return tail;
    }
    // extend alone would grow by doubling and keep up to twice the listing allocated for good
    chunks.reserve_exact(tail.len());
    chunks.extend(tail);
    chunks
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
