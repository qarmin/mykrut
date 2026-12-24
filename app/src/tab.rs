use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use mykrut_core::{FileEntry, LocalFs, disk_space::DiskSpace};
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use zelazo::app::Task;

use crate::{
    errors::ListingFailure,
    i18n::tr,
    listing::{self, Sort},
    model::Msg,
    scroll_goal::ScrollGoal,
    scroll_memory::ScrollMemory,
    search::{Collection, Search},
    selection::Selection,
};

/// Up to so many selected items are found by comparing each entry with all of them.
const FEW_SELECTED: usize = 8;
pub(crate) const TYPEAHEAD_RESET: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
    /// Small icons with the name beside them, in as many columns as fit.
    Compact,
}

impl ViewMode {
    pub const ALL: [Self; 3] = [Self::List, Self::Grid, Self::Compact];

    /// The `view_mode` of the settings file: 0 list, 1 grid, 2 compact; anything else is a list.
    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    /// The mode Ctrl+G and the view button switch to: list and grid in turn, the compact view back to the list.
    pub fn toggled(self) -> Self {
        match self {
            Self::List => Self::Grid,
            Self::Grid | Self::Compact => Self::List,
        }
    }

    /// Cells in lines (grid and compact), not one row per item.
    pub fn is_cells(self) -> bool {
        self != Self::List
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::List => tr("List"),
            Self::Grid => tr("Icons"),
            Self::Compact => tr("Compact"),
        }
    }

    /// The toolbar icon of this mode.
    pub fn icon(self) -> &'static str {
        match self {
            Self::List => "view-list",
            Self::Grid => "view-grid-medium",
            Self::Compact => "view-compact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
    PageUp(usize),
    PageDown(usize),
}

pub struct TypeAhead {
    pub buffer: String,
    pub at: Instant,
    /// An item starts with the buffer (the chip showing it turns to the danger color when none does).
    pub found: bool,
}

/// How a tab came to its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// It starts at its top.
    Anew,
    /// With Back or Forward: it is shown where it was left.
    Return,
}

/// One browsing context: a folder, its history, listing and selection.
pub struct Tab {
    pub id: u64,
    pub current: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub all: Vec<FileEntry>,
    pub order: Vec<u32>,
    pub folders: usize,
    pub selected: Selection,
    pub anchor: Option<usize>,
    pub cursor: Option<usize>,
    pub reveal: u64,
    /// Where the list goes whenever `reveal` is raised.
    pub scroll_goal: ScrollGoal,
    pub scroll_memory: ScrollMemory,
    /// How this folder is ordered: its own choice, else the default.
    pub sort: Sort,
    /// A path to select once the listing being loaded has it (the target of "open item location").
    pub locate: Vec<PathBuf>,
    /// The item that was current in each folder this tab left, for Back and Forward.
    pub left_at: std::collections::HashMap<PathBuf, PathBuf>,
    /// The items a grid shows, reported by the view; drives which thumbnails are loaded.
    pub visible: std::ops::Range<usize>,
    /// The folder was just opened: the view and the order it is shown in are still to be looked up.
    pub opening: Option<Opening>,
    pub loading: bool,
    /// Only the head of a big folder is in `all` so far.
    pub partial: bool,
    /// The folded names of `all` while it is `partial`, kept so each streamed chunk folds only its own names.
    pub folded: Vec<Box<str>>,
    /// The chunks of a reload the watcher asked for, held back so the shown listing changes once, at the end.
    pub quiet: Option<Vec<FileEntry>>,
    pub error: Option<ListingFailure>,
    pub path_text: String,
    pub editing_path: bool,
    /// Folders offered under the location field while it is edited.
    pub suggest: crate::path_suggest::Suggestions,
    pub listing_token: u64,
    /// When the folder was last changed before it was listed.
    pub changed: Option<std::time::SystemTime>,
    pub free_space: Option<DiskSpace>,
    pub type_ahead: Option<TypeAhead>,
    pub mode: ViewMode,
    pub search: Option<Search>,
    /// The deepest folder visited below `current` on its line: the path bar keeps its crumbs after going up.
    pub trail: PathBuf,
    /// Folders shown expanded in the list, see `expand.rs`.
    pub expanded: Vec<PathBuf>,
    /// Where each item of a trash can listing was trashed from, read from its `.trashinfo`.
    pub origins: Arc<std::collections::HashMap<PathBuf, PathBuf>>,
}

/// How many entries of a big folder are shown before the rest has been read.
const HEAD: usize = 2000;

/// The name a place has in the sidebar, when `path` is one whose folder is named otherwise.
fn place_title(path: &Path) -> Option<&'static str> {
    if crate::trash_view::is_root(path) {
        return Some(tr("Trash"));
    }
    (dirs::home_dir().as_deref() == Some(path)).then(|| tr("Home"))
}

/// The name of a folder where it stands alone: on a tab, in a heading.
pub fn folder_title(path: &Path) -> String {
    place_title(path).map_or_else(
        || {
            path.file_name()
                .map_or_else(|| "/".to_owned(), |name| name.to_string_lossy().into_owned())
        },
        str::to_owned,
    )
}

impl Tab {
    pub fn new(id: u64, path: PathBuf) -> Self {
        Self {
            id,
            path_text: path.display().to_string(),
            trail: path.clone(),
            expanded: Vec::new(),
            origins: Arc::default(),
            current: path,
            back: Vec::new(),
            forward: Vec::new(),
            all: Vec::new(),
            order: Vec::new(),
            folders: 0,
            selected: Selection::default(),
            anchor: None,
            cursor: None,
            reveal: 0,
            scroll_goal: ScrollGoal::default(),
            scroll_memory: ScrollMemory::default(),
            sort: Sort::default(),
            locate: Vec::new(),
            left_at: std::collections::HashMap::new(),
            visible: 0..0,
            opening: Some(Opening::Anew),
            loading: false,
            partial: false,
            folded: Vec::new(),
            quiet: None,
            error: None,
            editing_path: false,
            suggest: crate::path_suggest::Suggestions::default(),
            listing_token: 0,
            changed: None,
            free_space: None,
            type_ahead: None,
            mode: ViewMode::List,
            search: None,
        }
    }

    /// A new tab on the same folder, without its listing.
    pub fn duplicate(&self, id: u64) -> Self {
        Self::new(id, self.current.clone())
    }

    /// The list of files from several folders shown instead of the folder.
    pub fn collection(&self) -> Option<Collection> {
        self.search.as_ref()?.collection
    }

    /// The results of a search are shown, not a folder or a collection.
    pub fn is_search(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.collection.is_none())
    }

    /// What Back returns to: the list shown here or the folder.
    pub fn place(&self) -> PathBuf {
        let list = self.collection().map(|list| list.address().to_path_buf());
        list.unwrap_or_else(|| self.current.clone())
    }

    /// Under what the chosen order and view are kept; results of a search have none of their own.
    pub fn looks_of(&self) -> Option<PathBuf> {
        (!self.is_search()).then(|| self.place())
    }

    pub fn title(&self) -> String {
        if let Some(list) = self.collection() {
            return list.place().to_owned();
        }
        folder_title(&self.current)
    }

    /// What the title bar of the window says: a short name for a place, else the path.
    pub fn window_title(&self) -> String {
        match self.collection() {
            Some(list) => list.place().to_owned(),
            None => place_title(&self.current).map_or_else(
                || crate::location_column::home_text(&self.current, dirs::home_dir().as_deref()),
                str::to_owned,
            ),
        }
    }

    pub fn load(&mut self) -> Task<Msg> {
        self.quiet = None;
        self.listing_token += 1;
        self.loading = true;
        self.partial = false;
        self.selected.forget_counts();
        let (token, tab, path) = (self.listing_token, self.id, self.current.clone());
        self.changed = None;
        Task::stream(move |sender| {
            sender.send(Msg::ListingBegun {
                tab,
                token,
                changed: crate::watcher::changed_at(&path),
            });
            Msg::Listed {
                tab,
                token,
                result: crate::mock_chaos::gate("listing")
                    .map_err(ListingFailure::from)
                    .and_then(|()| {
                        let hidden = crate::hidden_list::HiddenNames::read(&path);
                        LocalFs::list_streaming(&path, HEAD, |mut chunk| {
                            hidden.mark(&mut chunk);
                            mykrut_core::trash_io::apply_deletion_times(&mut chunk);
                            sender.send(Msg::ListedChunk {
                                tab,
                                token,
                                entries: Arc::new(chunk),
                            });
                        })
                        .map(|mut listed| {
                            hidden.mark(&mut listed.entries);
                            listed
                        })
                        .map_err(|e| {
                            tracing::warn!(error = %e, "listing failed");
                            crate::errors::listing(&e)
                        })
                    })
                    .map(|mut listed| {
                        mykrut_core::trash_io::apply_deletion_times(&mut listed.entries);
                        listed.entries.extend(crate::trash_view::volume_entries(&path));
                        Arc::new(listed)
                    }),
                free_space: mykrut_core::disk_space::query(&path),
            }
        })
    }

    /// Lists the folder again; what is shown and selected stays until the new listing is complete.
    pub fn reload(&mut self) -> Task<Msg> {
        if self.loading || self.all.is_empty() || self.search.is_some() {
            self.load()
        } else {
            self.reload_quietly()
        }
    }

    /// [`Self::load`] that keeps showing the current listing until the new one is complete (no partial head of a big
    /// folder, no "Loading" in the status bar), for changes the folder watcher saw.
    pub fn reload_quietly(&mut self) -> Task<Msg> {
        let task = self.load();
        self.quiet = Some(Vec::new());
        task
    }

    pub fn navigate(&mut self, path: PathBuf, record_history: bool) -> Task<Msg> {
        #[cfg(test)]
        if crate::tests_explore::outside_jail(&path) {
            return Task::none();
        }
        if crate::mock::outside_sandbox(&path) {
            self.error = Some(tr("MOCK mode: cannot leave the sandbox").to_owned().into());
            return Task::none();
        }
        self.remember_item();
        self.remember_scroll();
        // going up to an ancestor selects the folder it was entered through, like Nautilus and Nemo
        self.locate = self
            .current
            .strip_prefix(&path)
            .ok()
            .and_then(|inside| inside.components().next())
            .map(|first| path.join(first))
            .into_iter()
            .collect();
        let left = self.place();
        if record_history && path != left {
            self.back.push(left);
            self.forward.clear();
        }
        self.current = path;
        if !self.trail.starts_with(&self.current) {
            self.trail = self.current.clone();
        }
        self.path_text = self.current.display().to_string();
        self.editing_path = false;
        if let Some(search) = self.search.take() {
            search.generation.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        }
        self.selected.clear();
        self.expanded.clear();
        self.origins = Arc::default();
        self.anchor = None;
        self.cursor = None;
        self.type_ahead = None;
        self.error = None;
        // else Ctrl+A and Delete while the folder loads would take the files of the one just left
        self.clear_listing();
        self.opening = Some(Opening::Anew);
        self.load()
    }

    pub fn go_up(&mut self) -> Task<Msg> {
        match self.folder_above().map(Path::to_path_buf) {
            Some(parent) => self.navigate(parent, true),
            None => Task::none(),
        }
    }

    /// `shown` with what only this tab knows; pins count in a plain folder only, results and the trash keep their order.
    fn own_shown(&self, shown: &listing::Shown) -> listing::Shown {
        listing::Shown {
            origins: (self.sort.key == listing::SortKey::Origin).then(|| Arc::clone(&self.origins)),
            pinned: shown.pinned.clone().filter(|_| self.can_expand()),
            ..shown.clone()
        }
    }

    pub fn rebuild(&mut self, shown: &listing::Shown) {
        self.order = listing::arrange(&self.all, &self.own_shown(shown), self.sort.key, self.sort.descending);
        if !self.expanded.is_empty() {
            self.order = crate::expand::nest(&self.order, &self.all, &self.current, &self.expanded);
        }
        self.folders = self.entries().filter(|e| e.is_dir()).count();
        if !self.selected.is_empty() {
            let present: HashSet<&Path> = self
                .order
                .iter()
                .filter_map(|&i| self.all.get(i as usize))
                .map(|e| e.path.as_path())
                .collect();
            self.selected.retain(|p| present.contains(p));
        }
        self.anchor = None;
        self.cursor = None;
    }

    /// Adds a chunk of a listing being streamed; the order is merged, the cursor and anchor stay on their entries.
    pub fn append(&mut self, entries: Vec<FileEntry>, shown: &listing::Shown) {
        let from = self.all.len();
        self.all.extend(entries);
        self.merge_from(from, shown);
    }

    /// Merges `all[from..]` into the order of the entries before it; the cursor and anchor stay on their entries.
    pub fn merge_from(&mut self, from: usize, shown: &listing::Shown) {
        if !self.expanded.is_empty() {
            self.rebuild_keeping_cursor(shown);
            return;
        }
        let entry_at = |row: Option<usize>, order: &[u32]| row.and_then(|r| order.get(r).copied());
        let (cursor, anchor) = (entry_at(self.cursor, &self.order), entry_at(self.anchor, &self.order));
        let own = self.own_shown(shown);
        self.order = listing::merge_tail(
            &self.all,
            &mut self.folded,
            &self.order,
            from,
            &own,
            self.sort.key,
            self.sort.descending,
        );
        let row_of = |entry: Option<u32>| entry.and_then(|e| self.order.iter().position(|&i| i == e));
        (self.cursor, self.anchor) = (row_of(cursor), row_of(anchor));
        self.folders += self
            .all
            .get(from..)
            .unwrap_or_default()
            .iter()
            .filter(|e| e.is_dir() && (shown.hidden || !e.is_hidden))
            .count();
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn entry(&self, row: usize) -> Option<&FileEntry> {
        self.all.get(*self.order.get(row)? as usize)
    }

    pub fn entries(&self) -> impl Iterator<Item = &FileEntry> {
        self.order.iter().filter_map(|&i| self.all.get(i as usize))
    }

    pub fn clear_listing(&mut self) {
        self.all.clear();
        self.order.clear();
        self.folders = 0;
        self.folded.clear();
    }

    /// In listing order. Quick also in a folder of 100 000 files, since every opened menu asks for it.
    pub fn selected_entries(&self) -> Vec<&FileEntry> {
        let wanted = self.selected.len();
        if wanted <= FEW_SELECTED {
            // whole strings: comparing or hashing a path goes over its components
            let paths: Vec<_> = self.selected.paths().map(|p| p.as_os_str()).collect();
            let found: Vec<_> = self
                .entries()
                .filter(|e| paths.contains(&e.path.as_os_str()))
                .take(wanted)
                .collect();
            if found.len() == wanted {
                return found;
            }
        }
        let (all, selected) = (&self.all, &self.selected);
        self.order
            .par_iter()
            .filter_map(|&i| all.get(i as usize))
            .filter(|e| selected.contains(&e.path))
            .collect()
    }

    /// In listing order, so batch operations (bulk rename numbering, copies) are deterministic.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        if self.selected.is_empty() {
            return Vec::new();
        }
        let ordered: Vec<PathBuf> = self.selected_entries().iter().map(|e| e.path.clone()).collect();
        if ordered.len() == self.selected.len() {
            ordered
        } else {
            self.selected.paths().cloned().collect()
        }
    }

    pub fn in_trash(&self) -> bool {
        crate::trash_view::contains(&self.current)
    }

    /// Not from the trash can itself: its parent is the hidden `~/.local/share/Trash` with the info files.
    pub fn folder_above(&self) -> Option<&Path> {
        self.current
            .parent()
            .filter(|_| self.collection().is_none() && !crate::trash_view::is_root(&self.current))
    }

    pub fn can_go_up(&self) -> bool {
        self.folder_above().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_scrolls_only_when_the_row_is_outside() {
        assert_eq!(Tab::reveal_span(1.0 * 28.0, 28.0, 0.0, 280.0), 0.0);
        assert_eq!(
            Tab::reveal_span(20.0 * 28.0, 28.0, 0.0, 280.0),
            20.0 * 28.0 + 28.0 - 280.0
        );
        assert_eq!(Tab::reveal_span(2.0 * 28.0, 28.0, 300.0, 280.0), 56.0);
    }
}
