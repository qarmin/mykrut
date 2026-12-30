use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use mykrut_core::{FileEntry, ThumbSize, display_thumbnail};
use zelazo::{app::Task, raster::SharedAssets, scene::Rgba8Image};

use crate::{
    dir_counts::Reach,
    model::Msg,
    tab::{Tab, ViewMode},
    thumb_limit::ThumbLimit,
};

/// Longest side of the pixels kept in memory; the on-disk cache may be larger.
const MEMORY_THUMB_PX: u32 = 256;
const APP_NAME: &str = "mykrut";
const MAX_IN_FLIGHT: usize = 4;
/// Rows beyond the visible ones that are loaded ahead (and protected from eviction).
const MARGIN_ITEMS: usize = 60;
/// Folders whose file system kind is remembered; past this the memory starts over. Far more than the files a window
/// shows at once, each of which may be in a folder of its own in results.
const MAX_REMEMBERED_FOLDERS: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub source: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
enum Slot {
    Loading,
    Ready { ready: Ready, bytes: usize },
    Failed,
}

#[derive(Debug)]
struct Held {
    slot: Slot,
    /// When the file was last changed as its thumbnail was asked for; one changed since gets another.
    of: SystemTime,
}

pub struct Thumbs {
    pub shared: SharedAssets,
    slots: HashMap<PathBuf, Held>,
    used_bytes: usize,
    budget_bytes: usize,
    in_flight: usize,
    pub size: ThumbSize,
    /// Which folders get thumbnails: those on local file systems, all, or none.
    pub reach: Reach,
    pub limit: ThumbLimit,
    /// Folder -> on a network file system; `None` while a worker finds out, since that can take for ever.
    network: HashMap<PathBuf, Option<bool>>,
}

fn asset_name(path: &Path) -> String {
    format!("thumb:{}", path.display())
}

fn has_thumbnail(entry: &FileEntry) -> bool {
    if entry.is_dir() {
        return false;
    }
    let mime = entry.mime.unwrap_or_default();
    mime.starts_with("image/")
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
        || mime == "application/pdf"
        || mykrut_core::thumbnails::has_thumbnailer(mime)
}

impl Thumbs {
    pub fn new(shared: SharedAssets, budget_mb: u32) -> Self {
        Self {
            shared,
            slots: HashMap::new(),
            used_bytes: 0,
            budget_bytes: if budget_mb == 0 {
                usize::MAX
            } else {
                budget_mb as usize * 1024 * 1024
            },
            in_flight: 0,
            size: ThumbSize::Normal,
            reach: Reach::default(),
            limit: ThumbLimit::default(),
            network: HashMap::new(),
        }
    }

    fn reaches(&self, folder: &Path) -> bool {
        match self.reach {
            Reach::All => true,
            Reach::Never => false,
            Reach::LocalOnly => self.network.get(folder) == Some(&Some(false)),
        }
    }

    /// Asks for the kind of file system of the folders of `entries` that are not known yet. Results of a search and
    /// Recent have files from all over.
    fn ask_folders<'a>(&mut self, entries: impl Iterator<Item = &'a FileEntry>) -> Vec<Task<Msg>> {
        if self.reach != Reach::LocalOnly {
            return Vec::new();
        }
        if self.network.len() >= MAX_REMEMBERED_FOLDERS {
            self.network.clear();
        }
        let mut asked = Vec::new();
        for folder in entries.filter_map(|entry| entry.path.parent()) {
            if !self.network.contains_key(folder) {
                self.network.insert(folder.to_path_buf(), None);
                let folder = folder.to_path_buf();
                asked.push(Task::run(move || Msg::ThumbFolder {
                    network: crate::dir_counts::is_network_fs(&folder, &crate::mount_table::MountTable::read()),
                    folder,
                }));
            }
        }
        asked
    }

    pub fn folder_known(&mut self, folder: PathBuf, network: bool) {
        self.network.insert(folder, Some(network));
    }

    pub fn with_size(mut self, size: ThumbSize) -> Self {
        self.size = size;
        self
    }

    pub fn with_reach(mut self, reach: Reach) -> Self {
        self.reach = reach;
        self
    }

    pub fn with_limit(mut self, limit: ThumbLimit) -> Self {
        self.limit = limit;
        self
    }

    fn wants(&self, entry: &FileEntry) -> bool {
        self.limit.allows(entry)
            && has_thumbnail(entry)
            && entry.path.parent().is_some_and(|folder| self.reaches(folder))
            && match self.slots.get(&entry.path) {
                None => true,
                Some(Held {
                    slot: Slot::Loading, ..
                }) => false,
                // Recent dates its files by their use, which is later: with `!=` two panes would ask in turns for ever
                Some(held) => entry.mtime > held.of,
            }
    }

    fn start(&mut self, entry: &FileEntry) -> Task<Msg> {
        self.forget(&entry.path);
        let held = Held {
            slot: Slot::Loading,
            of: entry.mtime,
        };
        self.slots.insert(entry.path.clone(), held);
        self.in_flight += 1;
        self.job(entry.path.clone())
    }

    fn forget(&mut self, path: &Path) {
        if let Some(Held {
            slot: Slot::Ready { bytes, .. },
            ..
        }) = self.slots.remove(path)
        {
            self.used_bytes = self.used_bytes.saturating_sub(bytes);
            self.shared.remove(&asset_name(path));
        }
    }

    pub fn ready(&self, path: &Path) -> Option<&Ready> {
        match self.slots.get(path).map(|held| &held.slot) {
            Some(Slot::Ready { ready, .. }) => Some(ready),
            _ => None,
        }
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// Forget everything, e.g. when the thumbnail size changes.
    pub fn clear(&mut self) {
        for path in self.slots.keys() {
            self.shared.remove(&asset_name(path));
        }
        self.slots.clear();
        self.used_bytes = 0;
    }

    /// Starts loading what the list and grid panes show (and a margin around it), evicting far-away thumbnails above the budget.
    pub fn pump(&mut self, panes: &[(usize, &Tab)]) -> Task<Msg> {
        let mut visible_first: Vec<&FileEntry> = Vec::new();
        let mut margins: Vec<&FileEntry> = Vec::new();
        for (_, tab) in panes {
            let total = tab.len();
            let visible = if tab.visible.is_empty() {
                0..total.min(MARGIN_ITEMS)
            } else {
                tab.visible.start.min(total)..tab.visible.end.min(total)
            };
            let from = visible.start.saturating_sub(MARGIN_ITEMS);
            let to = (visible.end + MARGIN_ITEMS).min(total);
            visible_first.extend(visible.clone().filter_map(|i| tab.entry(i)));
            margins.extend(
                (from..visible.start)
                    .chain(visible.end..to)
                    .filter_map(|i| tab.entry(i)),
            );
        }
        self.evict(&visible_first.iter().chain(&margins).map(|e| e.path.as_path()).collect());
        let mut jobs = self.ask_folders(
            visible_first
                .iter()
                .chain(&margins)
                .copied()
                .filter(|entry| has_thumbnail(entry)),
        );
        for entry in visible_first.into_iter().chain(margins) {
            if self.in_flight >= MAX_IN_FLIGHT {
                break;
            }
            if self.wants(entry) {
                jobs.push(self.start(entry));
            }
        }
        Task::batch(jobs)
    }

    /// Starts loading the thumbnail of one entry outside the grid (the details pane) when it has none yet.
    pub fn want(&mut self, entry: &FileEntry) -> Task<Msg> {
        if !has_thumbnail(entry) {
            return Task::none();
        }
        let asked = self.ask_folders(std::iter::once(entry));
        if self.in_flight >= MAX_IN_FLIGHT || !self.wants(entry) {
            return Task::batch(asked);
        }
        self.start(entry)
    }

    fn job(&self, path: PathBuf) -> Task<Msg> {
        let shared = self.shared.clone();
        let size = self.size;
        crate::apart::run(path, move |path| Msg::ThumbReady {
            ready: render(path, size, &shared),
            path: path.to_path_buf(),
        })
    }

    pub fn finished(&mut self, path: PathBuf, ready: Option<Ready>) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let of = self.slots.get(&path).map_or(SystemTime::UNIX_EPOCH, |held| held.of);
        let slot = match ready {
            Some(ready) => {
                let bytes = ready.width as usize * ready.height as usize * 4;
                self.used_bytes += bytes;
                Slot::Ready { ready, bytes }
            }
            None => Slot::Failed,
        };
        self.slots.insert(path, Held { slot, of });
    }

    fn evict(&mut self, protected: &std::collections::HashSet<&Path>) {
        if self.used_bytes <= self.budget_bytes {
            return;
        }
        let victims: Vec<PathBuf> = self
            .slots
            .iter()
            .filter(|(p, held)| matches!(held.slot, Slot::Ready { .. }) && !protected.contains(p.as_path()))
            .map(|(p, _)| p.clone())
            .collect();
        for path in victims {
            if self.used_bytes <= self.budget_bytes {
                break;
            }
            self.forget(&path);
        }
    }
}

/// Generates (or finds in the freedesktop cache) the thumbnail and hands the pixels to the renderer's assets.
fn render(path: &Path, size: ThumbSize, shared: &SharedAssets) -> Option<Ready> {
    let px = size.pixels().min(MEMORY_THUMB_PX);
    let image = display_thumbnail(path, size, APP_NAME, px)?;
    let (width, height) = (image.width(), image.height());
    let data = image.into_rgba8();
    let source = shared.replace(&asset_name(path), Rgba8Image { width, height, data });
    Some(Ready { source, width, height })
}

impl crate::model::FileManager {
    /// Starts the background work for what the panes show: thumbnails and folder item counts.
    /// Like [`Self::pump_thumbnails`], and when nothing started (and `view_changed` is false) nothing the view reads
    /// changed either, so the window skips building it again (a scroll step builds it once instead of twice).
    pub(crate) fn pump_keeping_view(&mut self, view_changed: bool) -> Task<Msg> {
        let task = self.pump_thumbnails();
        if task.is_none() && !view_changed {
            Task::keep_view()
        } else {
            task
        }
    }

    pub(crate) fn pump_thumbnails(&mut self) -> Task<Msg> {
        Task::batch([self.pump_counts(), self.pump_view_thumbnails()])
    }

    fn pump_view_thumbnails(&mut self) -> Task<Msg> {
        let shown: Vec<usize> = match self.split {
            Some(pair) => pair.to_vec(),
            None => vec![self.active.min(self.tabs.len() - 1)],
        };
        let Self { tabs, thumbs, .. } = self;
        let panes: Vec<(usize, &Tab)> = shown
            .into_iter()
            .filter_map(|i| tabs.get(i).filter(|t| t.mode != ViewMode::Compact).map(|t| (i, t)))
            .collect();
        if panes.is_empty() {
            return Task::none();
        }
        thumbs.pump(&panes)
    }
}
