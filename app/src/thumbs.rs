use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use mykrut_core::{FileEntry, ThumbSize, generate_or_fail};
use zelazo_app::Task;
use zelazo_raster_cpu::SharedAssets;
use zelazo_scene::Rgba8Image;

use crate::model::Msg;
use crate::tab::Tab;

/// Longest side of the pixels kept in memory; the on-disk cache may be larger.
const MEMORY_THUMB_PX: u32 = 256;
const APP_NAME: &str = "mykrut";
const MAX_IN_FLIGHT: usize = 4;
/// Rows beyond the visible ones that are loaded ahead (and protected from eviction).
const MARGIN_ITEMS: usize = 60;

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

/// Where the grid currently looks, written by the view and read when thumbnails are requested.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    pub cols: usize,
    pub row_height: f32,
    pub viewport_height: f32,
    pub scroll_y: f64,
}

impl Geometry {
    pub fn visible_items(&self, total: usize) -> Range<usize> {
        if self.cols == 0 || self.row_height <= 0.0 {
            return 0..total.min(MARGIN_ITEMS);
        }
        let first_row = (self.scroll_y / f64::from(self.row_height)).floor().max(0.0) as usize;
        let rows = (f64::from(self.viewport_height) / f64::from(self.row_height)).ceil() as usize + 1;
        let start = first_row * self.cols;
        start.min(total)..((first_row + rows) * self.cols).min(total)
    }
}

pub struct Thumbs {
    pub shared: SharedAssets,
    /// What each grid pane shows, by tab index; written by the view, read when thumbnails are pumped.
    pub geometry: Arc<Mutex<HashMap<usize, Geometry>>>,
    slots: HashMap<PathBuf, Slot>,
    used_bytes: usize,
    budget_bytes: usize,
    in_flight: usize,
    pub size: ThumbSize,
}

fn asset_name(path: &Path) -> String {
    format!("thumb:{}", path.display())
}

fn wants_thumbnail(entry: &FileEntry) -> bool {
    if entry.is_dir() {
        return false;
    }
    let mime = entry.mime.as_deref().unwrap_or_default();
    mime.starts_with("image/") || mime.starts_with("video/") || mime.starts_with("audio/") || mime == "application/pdf"
}

impl Thumbs {
    pub fn new(shared: SharedAssets, budget_mb: u32) -> Self {
        Self {
            shared,
            geometry: Arc::new(Mutex::new(HashMap::new())),
            slots: HashMap::new(),
            used_bytes: 0,
            budget_bytes: if budget_mb == 0 {
                usize::MAX
            } else {
                budget_mb as usize * 1024 * 1024
            },
            in_flight: 0,
            size: ThumbSize::Normal,
        }
    }

    pub fn with_size(mut self, size: ThumbSize) -> Self {
        self.size = size;
        self
    }

    pub fn geometry(&self, tab_index: usize) -> Geometry {
        self.geometry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&tab_index)
            .copied()
            .unwrap_or_default()
    }

    pub fn ready(&self, path: &Path) -> Option<&Ready> {
        match self.slots.get(path) {
            Some(Slot::Ready { ready, .. }) => Some(ready),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[cfg(test)]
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

    /// Starts loading what the grid panes show (and a margin around it), evicting far-away thumbnails above the budget.
    pub fn pump(&mut self, panes: &[(usize, &Tab)]) -> Task<Msg> {
        let mut visible_first: Vec<&FileEntry> = Vec::new();
        let mut margins: Vec<&FileEntry> = Vec::new();
        for (index, tab) in panes {
            let total = tab.len();
            let visible = self.geometry(*index).visible_items(total);
            let from = visible.start.saturating_sub(MARGIN_ITEMS);
            let to = (visible.end + MARGIN_ITEMS).min(total);
            visible_first.extend((visible.start..visible.end).filter_map(|i| tab.entry(i)));
            margins.extend(
                (from..visible.start)
                    .chain(visible.end..to)
                    .filter_map(|i| tab.entry(i)),
            );
        }
        self.evict(&visible_first.iter().chain(&margins).map(|e| e.path.as_path()).collect());
        let mut jobs = Vec::new();
        for entry in visible_first.into_iter().chain(margins).filter(|e| wants_thumbnail(e)) {
            if self.in_flight >= MAX_IN_FLIGHT {
                break;
            }
            if self.slots.contains_key(&entry.path) {
                continue;
            }
            self.slots.insert(entry.path.clone(), Slot::Loading);
            self.in_flight += 1;
            jobs.push(self.job(entry.path.clone()));
        }
        Task::batch(jobs)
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
    let thumb_path = generate_or_fail(path, size, APP_NAME)?;
    let px = size.pixels().min(MEMORY_THUMB_PX);
    let thumb = imagia::thumbnail_file(&thumb_path, px, px).ok()?;
    let (width, height) = (thumb.image.width(), thumb.image.height());
    let data = thumb.image.into_rgba8();
    let source = shared.replace(&asset_name(path), Rgba8Image { width, height, data });
    Some(Ready { source, width, height })
}
