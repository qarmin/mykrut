use std::{
    collections::HashMap,
    path::{Path, PathBuf},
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
/// Folders whose file system kind is remembered; past this the memory starts over.
const MAX_REMEMBERED_FOLDERS: usize = 64;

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

pub struct Thumbs {
    pub shared: SharedAssets,
    slots: HashMap<PathBuf, Slot>,
    used_bytes: usize,
    budget_bytes: usize,
    in_flight: usize,
    pub size: ThumbSize,
    /// Which folders get thumbnails: those on local file systems, all, or none.
    pub reach: Reach,
    pub limit: ThumbLimit,
    /// Folder -> on a network file system, so `statfs` runs once per folder and not on every message.
    network: HashMap<PathBuf, bool>,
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

    fn reaches(&mut self, folder: &Path) -> bool {
        match self.reach {
            Reach::All => true,
            Reach::Never => false,
            Reach::LocalOnly => {
                if let Some(&network) = self.network.get(folder) {
                    return !network;
                }
                if self.network.len() >= MAX_REMEMBERED_FOLDERS {
                    self.network.clear();
                }
                let network = crate::dir_counts::is_network_fs(folder);
                self.network.insert(folder.to_path_buf(), network);
                !network
            }
        }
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
        self.limit.allows(entry) && has_thumbnail(entry)
    }

    pub fn ready(&self, path: &Path) -> Option<&Ready> {
        match self.slots.get(path) {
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
        for (_, tab) in panes.iter().filter(|(_, tab)| self.reaches(&tab.current)) {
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
        let mut jobs = Vec::new();
        for entry in visible_first.into_iter().chain(margins) {
            if self.in_flight >= MAX_IN_FLIGHT {
                break;
            }
            if !self.wants(entry) || self.slots.contains_key(&entry.path) {
                continue;
            }
            self.slots.insert(entry.path.clone(), Slot::Loading);
            self.in_flight += 1;
            jobs.push(self.job(entry.path.clone()));
        }
        Task::batch(jobs)
    }

    /// Starts loading the thumbnail of one entry outside the grid (the details pane) when it has none yet.
    pub fn want(&mut self, entry: &FileEntry) -> Task<Msg> {
        if !self.wants(entry) || self.in_flight >= MAX_IN_FLIGHT || self.slots.contains_key(&entry.path) {
            return Task::none();
        }
        if !entry.path.parent().is_some_and(|folder| self.reaches(folder)) {
            return Task::none();
        }
        self.slots.insert(entry.path.clone(), Slot::Loading);
        self.in_flight += 1;
        self.job(entry.path.clone())
    }

    fn job(&self, path: PathBuf) -> Task<Msg> {
        let shared = self.shared.clone();
        let size = self.size;
        Task::run(move || {
            let ready = render(&path, size, &shared);
            Msg::ThumbReady { path, ready }
        })
    }

    pub fn finished(&mut self, path: PathBuf, ready: Option<Ready>) {
        self.in_flight = self.in_flight.saturating_sub(1);
        match ready {
            Some(ready) => {
                let bytes = ready.width as usize * ready.height as usize * 4;
                self.used_bytes += bytes;
                self.slots.insert(path, Slot::Ready { ready, bytes });
            }
            None => {
                self.slots.insert(path, Slot::Failed);
            }
        }
    }

    fn evict(&mut self, protected: &std::collections::HashSet<&Path>) {
        if self.used_bytes <= self.budget_bytes {
            return;
        }
        let victims: Vec<PathBuf> = self
            .slots
            .iter()
            .filter(|(p, s)| matches!(s, Slot::Ready { .. }) && !protected.contains(p.as_path()))
            .map(|(p, _)| p.clone())
            .collect();
        for path in victims {
            if self.used_bytes <= self.budget_bytes {
                break;
            }
            if let Some(Slot::Ready { bytes, .. }) = self.slots.remove(&path) {
                self.used_bytes = self.used_bytes.saturating_sub(bytes);
                self.shared.remove(&asset_name(&path));
            }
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
