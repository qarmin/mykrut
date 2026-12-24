//! Item counts shown in the Size column for folders ("12 items", as in Nautilus and Nemo), counted on workers for
//! the rows on screen and kept until the folder's modification time changes.
//!
//! A pane sorted by Size needs the counts of all its folders: they are counted in batches and the pane is put in order
//! once, when the last one is there, so rows do not wander while counting.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use zelazo::app::Task;

use crate::{
    listing::SortKey,
    model::{FileManager, Msg},
    mount_table::MountTable,
    tab::Tab,
};

const MAX_IN_FLIGHT: usize = 4;
/// Rows beyond the visible ones that are counted ahead.
const MARGIN_ITEMS: usize = 20;
/// Above this many remembered folders the cache starts over, so browsing a huge tree does not grow it forever.
const MAX_SLOTS: usize = 20_000;
/// Folders one worker job counts for a pane sorted by Size.
const BATCH: usize = 64;
/// Folders of one pane counted for sorting; both panes together stay below [`MAX_SLOTS`], else the cache would start
/// over again and again.
const MAX_SORTED: usize = MAX_SLOTS / 2 - 1_000;

/// Where a costly background job (folder item counts, thumbnails) runs, stored in the settings file as its index;
/// Nautilus and Nemo offer the same three choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    LocalOnly,
    All,
    Never,
}

impl Reach {
    pub const ALL: [Self; 3] = [Self::LocalOnly, Self::All, Self::Never];

    pub fn label(self) -> &'static str {
        match self {
            Self::LocalOnly => crate::i18n::tr("Local only"),
            Self::All => crate::i18n::tr("All"),
            Self::Never => crate::i18n::tr("Never"),
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|c| *c == self).map_or(0, |i| i as u8)
    }
}

#[derive(Debug)]
enum Slot {
    Loading,
    Counted {
        count: u32,
        modified: SystemTime,
    },
    /// Unreadable, or on a network file system while only local folders are counted.
    Skipped {
        modified: SystemTime,
    },
}

pub struct DirCounts {
    pub mode: Reach,
    slots: HashMap<PathBuf, Slot>,
    /// The last known count of every folder, outdated ones too: what a sort by Size goes by until the new count is in.
    known: Arc<HashMap<PathBuf, u32>>,
    /// Counting for a pane sorted by Size has started and the pane was not put in order since.
    unsorted: bool,
    in_flight: usize,
    /// Whether hidden entries are counted; the cache starts over when it changes.
    hidden: bool,
    /// Results of jobs started before the cache was cleared are dropped.
    generation: u64,
}

/// What a worker found in one folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub count: Option<u32>,
}

impl DirCounts {
    pub fn new(mode: Reach) -> Self {
        Self {
            mode,
            slots: HashMap::new(),
            known: Arc::default(),
            unsorted: false,
            in_flight: 0,
            hidden: false,
            generation: 0,
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.known = Arc::default();
        self.generation += 1;
    }

    pub fn known(&self) -> Arc<HashMap<PathBuf, u32>> {
        Arc::clone(&self.known)
    }

    /// The number of entries in a folder row, once counted and still current.
    pub fn count(&self, path: &Path, modified: SystemTime) -> Option<u32> {
        match self.slots.get(path) {
            Some(Slot::Counted { count, modified: at }) if *at == modified => Some(*count),
            _ => None,
        }
    }

    fn wanted<'a>(&self, panes: &[&'a Tab]) -> Vec<&'a mykrut_core::FileEntry> {
        if self.mode == Reach::Never {
            return Vec::new();
        }
        let mut wanted = Vec::new();
        for tab in panes {
            let total = tab.len();
            let visible = if tab.visible.is_empty() {
                0..total.min(MARGIN_ITEMS)
            } else {
                tab.visible.start.min(total)..(tab.visible.end + MARGIN_ITEMS).min(total)
            };
            let first = wanted.len();
            wanted.extend(visible.filter_map(|i| tab.entry(i)).filter(|e| e.is_dir()));
            if tab.sort.key == SortKey::Size && tab.folders <= MAX_SORTED {
                let on_screen: HashSet<&Path> = wanted.iter().skip(first).map(|e| e.path.as_path()).collect();
                wanted.extend(
                    tab.entries()
                        .filter(|e| e.is_dir() && !on_screen.contains(e.path.as_path())),
                );
            }
        }
        wanted
    }

    fn is_current(&self, path: &Path, modified: SystemTime) -> bool {
        match self.slots.get(path) {
            Some(Slot::Loading) => true,
            Some(Slot::Counted { modified: at, .. } | Slot::Skipped { modified: at }) => *at == modified,
            None => false,
        }
    }

    /// Folders on screen that still wait for a count; tests and screens wait for none.
    pub fn pending(&self, panes: &[&Tab]) -> usize {
        self.in_flight
            + self
                .wanted(panes)
                .iter()
                .filter(|e| !self.is_current(&e.path, e.mtime))
                .count()
    }

    /// Starts counting the folders the panes show that have no current count.
    pub fn pump(&mut self, panes: &[&Tab], hidden: bool) -> Task<Msg> {
        if hidden != self.hidden {
            self.hidden = hidden;
            self.clear();
        }
        if self.slots.len() > MAX_SLOTS {
            self.clear();
        }
        let wanted: Vec<(PathBuf, SystemTime)> = self
            .wanted(panes)
            .into_iter()
            .filter(|e| !self.is_current(&e.path, e.mtime))
            .map(|e| (e.path.clone(), e.mtime))
            .collect();
        let sorting = panes.iter().any(|tab| tab.sort.key == SortKey::Size);
        self.unsorted |= sorting && !wanted.is_empty();
        let mut jobs = Vec::new();
        for folders in wanted.chunks(if sorting { BATCH } else { 1 }) {
            if self.in_flight >= MAX_IN_FLIGHT {
                break;
            }
            let folders = folders.to_vec();
            for (path, _) in &folders {
                self.slots.insert(path.clone(), Slot::Loading);
            }
            self.in_flight += 1;
            let (generation, mode) = (self.generation, self.mode);
            let Some((first, _)) = folders.first().cloned() else {
                break;
            };
            jobs.push(crate::apart::run(first, move |_| {
                let mounts = MountTable::read();
                let counts = folders
                    .into_iter()
                    .map(|(path, modified)| Counted {
                        count: Some(&path)
                            .filter(|path| mode != Reach::LocalOnly || !is_network_fs(path, &mounts))
                            .and_then(|path| count_entries(path, hidden)),
                        path,
                        modified,
                    })
                    .collect();
                Msg::DirsCounted { generation, counts }
            }));
        }
        Task::batch(jobs)
    }

    pub fn finished(&mut self, generation: u64, counts: Vec<Counted>) {
        self.in_flight = self.in_flight.saturating_sub(1);
        if generation != self.generation {
            return;
        }
        let known = Arc::make_mut(&mut self.known);
        for Counted { path, modified, count } in counts {
            let slot = if let Some(count) = count {
                known.insert(path.clone(), count);
                Slot::Counted { count, modified }
            } else {
                known.remove(&path);
                Slot::Skipped { modified }
            };
            self.slots.insert(path, slot);
        }
    }
}

pub(crate) fn count_entries(path: &Path, hidden: bool) -> Option<u32> {
    let entries = std::fs::read_dir(path).ok()?;
    let count = entries
        .filter_map(Result::ok)
        .filter(|e| hidden || !e.file_name().as_encoded_bytes().starts_with(b"."))
        .count();
    u32::try_from(count).ok()
}

/// `statfs` magic numbers of file systems where listing a folder means network round trips (FUSE covers gvfs, sshfs
/// and rclone mounts).
const NETWORK_FS_MAGIC: [i64; 9] = [
    0x6969,      // NFS
    0x517B,      // SMB
    0xFF53_4D42, // CIFS
    0xFE53_4D42, // SMB2
    0x6573_5546, // FUSE
    0x0102_1997, // 9P
    0x00C3_6400, // Ceph
    0x5346_414F, // AFS
    0x0BD0_0BD0, // Lustre
];

/// A server in the table of mounts is told without asking it; it may be gone and never answer.
pub(crate) fn is_network_fs(path: &Path, mounts: &MountTable) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    if mounts.on_server(path) {
        return true;
    }
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut stats = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: c_path is a valid NUL-terminated string and stats points to writable memory of the right size.
    let result = unsafe { libc::statfs(c_path.as_ptr(), stats.as_mut_ptr()) };
    if result != 0 {
        return false;
    }
    // SAFETY: statfs returned 0, so it filled the struct.
    let kind = unsafe { stats.assume_init() }.f_type;
    #[expect(
        clippy::unnecessary_cast,
        reason = "f_type is i64 on 64-bit Linux, a 32-bit type elsewhere"
    )]
    NETWORK_FS_MAGIC.contains(&(kind as i64))
}

impl FileManager {
    fn shown_tabs(&self) -> Vec<usize> {
        match self.split {
            Some(pair) => pair.to_vec(),
            None => vec![self.active.min(self.tabs.len() - 1)],
        }
    }

    fn shown_panes(&self) -> Vec<&Tab> {
        self.shown_tabs().into_iter().filter_map(|i| self.tabs.get(i)).collect()
    }

    /// Puts the panes sorted by Size in order once all their folders are counted.
    fn sort_counted(&mut self) -> Task<Msg> {
        if !self.dir_counts.unsorted || self.counts_pending() > 0 {
            return Task::none();
        }
        self.dir_counts.unsorted = false;
        self.sort_by_counts();
        // other rows may be on screen now
        self.pump_thumbnails()
    }

    fn sort_by_counts(&mut self) {
        let shown = self.shown();
        for i in self.shown_tabs() {
            if let Some(tab) = self.tabs.get_mut(i).filter(|t| t.sort.key == SortKey::Size) {
                tab.rebuild_keeping_cursor(&shown);
            }
        }
    }

    pub(crate) fn pump_counts(&mut self) -> Task<Msg> {
        let hidden = self.show_hidden;
        let shown = self.shown_tabs();
        let Self { tabs, dir_counts, .. } = self;
        let panes: Vec<&Tab> = shown.into_iter().filter_map(|i| tabs.get(i)).collect();
        dir_counts.pump(&panes, hidden)
    }

    pub fn counts_pending(&self) -> usize {
        self.dir_counts.pending(&self.shown_panes())
    }

    /// The Size column text of a folder row: its item count, or nothing until it is known.
    pub(crate) fn folder_size_text(&self, entry: &mykrut_core::FileEntry) -> String {
        match self.dir_counts.count(&entry.path, entry.mtime) {
            Some(count) => crate::tab_status::count_items(count as usize),
            None => String::new(),
        }
    }

    pub(crate) fn apply_counts(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::DirsCounted { generation, counts } => {
                self.dir_counts.finished(generation, counts);
                let more = self.pump_counts();
                return Task::batch([more, self.sort_counted()]);
            }
            Msg::SetCountItems(mode) => {
                self.dir_counts.mode = mode;
                self.dir_counts.clear();
                self.sort_by_counts();
                self.persist();
                return self.pump_counts();
            }
            Msg::SetThumbnails(reach) => {
                self.thumbs.reach = reach;
                self.thumbs.clear();
                self.persist();
                return self.pump_thumbnails();
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_entries_are_counted_only_when_shown() {
        let dir = crate::tests::test_root().join(format!("mykrut-dir-counts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a", "b", ".c"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        assert_eq!(count_entries(&dir, false), Some(2));
        assert_eq!(count_entries(&dir, true), Some(3));
        assert_eq!(count_entries(&dir.join("missing"), true), None);
    }

    #[test]
    fn the_setting_round_trips_through_its_index() {
        for mode in Reach::ALL {
            assert_eq!(Reach::from_index(mode.index()), mode);
        }
        assert_eq!(Reach::from_index(9), Reach::LocalOnly);
    }
}
