use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

use mykrut_core::{
    FileEntry, LocalFs,
    search_filter::{DateFilter, KindFilter, SizeFilter},
};
use zelazo::{app::Task, widgets::DropdownState};

use crate::{
    history_menu::Direction,
    i18n::tr,
    listing::{Sort, SortKey},
    model::{FileManager, Msg},
    mount_table::MountTable,
    search_walk::{Criteria, spawn_walk},
    tab::Opening,
    text_fields::focus_selected,
};

/// The recent files view shows at most this many from disks, and as many from servers, the newest.
const MAX_RECENT: usize = 500;

const DEBOUNCE: Duration = Duration::from_millis(250);

pub struct Search {
    /// A list of files from all over instead of a query (recent or starred files): no search field.
    pub collection: Option<Collection>,
    pub criteria: Criteria,
    pub kind_menu: DropdownState,
    pub date_menu: DropdownState,
    pub size_menu: DropdownState,
    pub generation: Arc<AtomicU64>,
    pub searching: bool,
    /// The search ended at the most results it lists.
    pub more: bool,
    /// The folder listing that was replaced by the results.
    pub stash: Vec<FileEntry>,
    /// Results whose files were deleted, for when that is undone.
    pub gone: Vec<FileEntry>,
}

/// The lists of files from several folders a tab can show instead of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    /// The recently used files, ordered by when they were used.
    Recent,
    /// The starred files (`starred.rs`).
    Starred,
}

impl Collection {
    const ALL: [Self; 2] = [Self::Recent, Self::Starred];

    /// How it is written where a folder has its path: in the history of a tab and in the settings, and as other file
    /// managers call it.
    pub fn address(self) -> &'static Path {
        Path::new(match self {
            Self::Recent => "recent:///",
            Self::Starred => "starred:///",
        })
    }

    /// The message that shows it.
    pub const fn opens(self) -> Msg {
        match self {
            Self::Recent => Msg::ShowRecent,
            Self::Starred => Msg::ShowStarred,
        }
    }

    pub fn at(address: &Path) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.address() == address)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Recent => tr("Recently used files"),
            Self::Starred => tr("Starred files"),
        }
    }

    /// Its entry in the sidebar, which also names it in the path bar and on the tab.
    pub fn place(self) -> &'static str {
        match self {
            Self::Recent => tr("Recent"),
            Self::Starred => tr("Starred"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Starred => "starred",
        }
    }

    fn sort(self) -> Sort {
        match self {
            Self::Recent => Sort {
                key: SortKey::Modified,
                descending: true,
            },
            Self::Starred => Sort::default(),
        }
    }
}

impl Search {
    pub fn new(stash: Vec<FileEntry>) -> Self {
        Self {
            collection: None,
            criteria: Criteria::default(),
            kind_menu: DropdownState {
                selected: Some(0),
                ..DropdownState::default()
            },
            date_menu: DropdownState {
                selected: Some(0),
                ..DropdownState::default()
            },
            size_menu: DropdownState {
                selected: Some(0),
                ..DropdownState::default()
            },
            generation: Arc::new(AtomicU64::new(0)),
            searching: false,
            more: false,
            stash,
            gone: Vec::new(),
        }
    }

    /// One of the filters shows its choices.
    pub fn shows_a_list(&self) -> bool {
        [self.kind_menu, self.date_menu, self.size_menu]
            .iter()
            .any(|menu| menu.open)
    }
}

/// A search nobody sees any more ends, also that of a closed tab.
impl Drop for Search {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

/// What puts something into the folder shown, when a list of files from several folders is shown instead.
pub fn not_in_a_list(msg: &Msg) -> bool {
    matches!(
        msg,
        Msg::Paste
            | Msg::PasteLinks
            | Msg::Duplicate
            | Msg::MakeLink
            | Msg::StartNewFile
            | Msg::StartNewFolder
            | Msg::StartNewFolderWith
    )
}

impl FileManager {
    pub(crate) fn search_field(&self) -> String {
        crate::folder_bar::key(self.active, crate::folder_bar::SEARCH_FIELD)
    }

    /// From Recent and Starred, which have no search of their own, the search is of the folder they were opened over.
    pub(crate) fn show_search(&mut self) {
        if self.collection().is_some() {
            self.close_search();
            let tab = self.tab_mut();
            // the search is of that folder, so Back is not to lead to it once more
            tab.back.pop_if(|last| *last == tab.current);
        }
        let tab = self.tab_mut();
        if tab.search.is_none() {
            tab.remember_scroll();
            tab.open_at(0.0);
            let stash = std::mem::take(&mut tab.all);
            tab.search = Some(Search::new(stash));
            tab.order.clear();
            tab.selected.clear();
            tab.folders = 0;
        }
    }

    pub(crate) fn collection(&self) -> Option<Collection> {
        self.tab().collection()
    }

    fn open_collection(&mut self, kind: Collection) -> Task<Msg> {
        if self.collection() == Some(kind) {
            return self.refresh_collection(kind);
        }
        let tab = self.tab_mut();
        tab.back.push(tab.place());
        tab.forward.clear();
        self.show_collection(kind)
    }

    /// Lists the collection in place of the folder, which stays behind it.
    pub(crate) fn show_collection(&mut self, kind: Collection) -> Task<Msg> {
        self.close_search();
        let address = kind.address();
        let sort = self.folder_sorts.get(address).copied().unwrap_or(kind.sort());
        let mode = self.folder_views.get(address).copied().unwrap_or(self.default_view);
        let starred = self.starred.paths();
        let shown = self.shown();
        let tab = self.tab_mut();
        tab.remember_scroll();
        tab.open_at(0.0);
        let mut search = Search::new(std::mem::take(&mut tab.all));
        search.collection = Some(kind);
        search.searching = true;
        let generation = search.generation.fetch_add(1, Ordering::AcqRel) + 1;
        tab.search = Some(search);
        tab.opening = None;
        (tab.sort, tab.mode) = (sort, mode);
        tab.selected.clear();
        tab.rebuild(&shown);
        let id = tab.id;
        Task::stream(move |sender| {
            let (files, limit) = match kind {
                Collection::Recent => (read_recent(), MAX_RECENT),
                Collection::Starred => (starred.into_iter().map(|path| (path, None)).collect(), usize::MAX),
            };
            let table = MountTable::read();
            let (far, near): (Vec<_>, Vec<_>) = files.into_iter().partition(|(path, _)| table.on_server(path));
            let batch = move |files| Msg::SearchBatch {
                tab: id,
                generation,
                hits: collected(files, limit),
            };
            let done = Msg::SearchDone {
                tab: id,
                generation,
                more: false,
            };
            sender.send(batch(near));
            if far.is_empty() {
                return done;
            }
            // a server that is gone would keep the thread of the pool
            std::thread::spawn(move || {
                sender.send(batch(far));
                sender.send(done);
            });
            Msg::WentApart
        })
    }

    /// Reads the list again, in the order it is shown in.
    pub(crate) fn refresh_collection(&mut self, kind: Collection) -> Task<Msg> {
        let tab = self.tab();
        let (sort, mode) = (tab.sort, tab.mode);
        let task = self.show_collection(kind);
        let tab = self.tab_mut();
        (tab.sort, tab.mode) = (sort, mode);
        task
    }

    pub(crate) fn close_search(&mut self) {
        let shown = self.shown();
        let folder_sort = self.folder_sorts.get(&self.tab().current).copied();
        let sort = folder_sort.unwrap_or(self.default_sort);
        let tab = self.tab_mut();
        if let Some(mut search) = tab.search.take() {
            tab.sort = sort;
            tab.all = std::mem::take(&mut search.stash);
            tab.selected.clear();
            tab.rebuild(&shown);
            tab.opening = Some(Opening::Return);
        }
    }

    pub(crate) fn apply_search(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SearchOpen => {
                self.show_search();
                let query = self.tab().search.as_ref().map_or("", |s| s.criteria.query.as_str());
                return focus_selected(self.search_field(), query);
            }
            Msg::ResultsChecked { tab, gone, back } => self.results_checked(tab, &gone, &back),
            Msg::ShowRecent => return self.open_collection(Collection::Recent),
            Msg::ShowStarred => return self.open_collection(Collection::Starred),
            Msg::SearchClose => {
                let picked: Vec<_> = self.tab().selected.paths().cloned().collect();
                if self.collection().is_some() {
                    let task = self.go_history(Direction::Back, 1);
                    if !picked.is_empty() {
                        self.tab_mut().locate = picked;
                    }
                    return task;
                }
                self.close_search();
                // before the item is found, whose place counts for more than where the folder was left
                self.settle_opened();
                let tab = self.tab_mut();
                // a result from this very folder stays selected in it
                tab.locate = picked;
                tab.select_located();
            }
            Msg::SearchToResults => {
                let tab = self.tab_mut();
                if tab.len() == 0 {
                    return Task::none();
                }
                if tab.selected.is_empty() {
                    tab.select_row_keyboard(0, false);
                }
                return Task::focus(crate::key_focus::pane_key(self.active));
            }
            Msg::SearchEdited(text) => return self.restart_search(|search| search.criteria.query = text),
            Msg::SearchKind(input) => {
                return self.restart_search(|search| {
                    if let Some(i) = search.kind_menu.apply(input) {
                        search.criteria.kind = KindFilter::ALL.get(i).copied().unwrap_or_default();
                    }
                });
            }
            Msg::SearchDate(input) => {
                return self.restart_search(|search| {
                    if let Some(i) = search.date_menu.apply(input) {
                        search.criteria.date = DateFilter::ALL.get(i).copied().unwrap_or_default();
                    }
                });
            }
            Msg::SearchSize(input) => {
                return self.restart_search(|search| {
                    if let Some(i) = search.size_menu.apply(input) {
                        search.criteria.size = SizeFilter::ALL.get(i).copied().unwrap_or_default();
                    }
                });
            }
            Msg::SearchContents(on) => return self.restart_search(|search| search.criteria.contents = on),
            Msg::SearchStart { tab, generation } => {
                let hidden = self.show_hidden;
                if let Some(t) = self.tabs.iter().find(|t| t.id == tab)
                    && let Some(search) = &t.search
                    && search.generation.load(Ordering::Acquire) == generation
                {
                    return spawn_walk(
                        t.current.clone(),
                        search.criteria.clone(),
                        hidden,
                        search.generation.clone(),
                        generation,
                        tab,
                    );
                }
            }
            Msg::SearchBatch { tab, generation, hits } => {
                let shown = self.shown();
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab)
                    && t.search
                        .as_ref()
                        .is_some_and(|s| s.generation.load(Ordering::Acquire) == generation)
                {
                    let mut hits = hits;
                    mykrut_core::trash_io::apply_deletion_times(&mut hits);
                    t.all.extend(hits);
                    t.rebuild_keeping_cursor(&shown);
                }
            }
            Msg::SearchDone { tab, generation, more } => {
                if let Some(s) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.id == tab)
                    .and_then(|t| t.search.as_mut())
                    && s.generation.load(Ordering::Acquire) == generation
                {
                    s.searching = false;
                    s.more = more;
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// Searches again with the same criteria, for files that changed since.
    pub(crate) fn search_again(&mut self) -> Task<Msg> {
        let Some(search) = self.tab_mut().search.as_mut() else {
            return Task::none();
        };
        if search.criteria.is_empty() {
            return Task::none();
        }
        let criteria = std::mem::take(&mut search.criteria);
        self.restart_search(|search| search.criteria = criteria)
    }

    /// Applies `change` and starts the search again after a pause, unless the criteria stayed the same, as they do
    /// when a dropdown only opens or closes.
    fn restart_search(&mut self, change: impl FnOnce(&mut Search)) -> Task<Msg> {
        let shown = self.shown();
        let tab = self.tab_mut();
        let Some(search) = &mut tab.search else {
            return Task::none();
        };
        let before = search.criteria.clone();
        change(search);
        if search.criteria == before {
            return Task::none();
        }
        let generation = search.generation.fetch_add(1, Ordering::AcqRel) + 1;
        search.searching = !search.criteria.is_empty();
        search.more = false;
        let searching = search.searching;
        tab.all.clear();
        search.gone.clear();
        tab.rebuild(&shown);
        if !searching {
            return Task::none();
        }
        Task::timer(
            "search-debounce",
            DEBOUNCE,
            Msg::SearchStart {
                tab: tab.id,
                generation,
            },
        )
    }
}

/// A file of a collection, with its last use where that dates it.
type Collected = (PathBuf, Option<SystemTime>);

fn read_recent() -> Vec<Collected> {
    let files = mykrut_core::recent::list_path()
        .map(|list| mykrut_core::recent::read(&list))
        .transpose()
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "recent files");
            None
        })
        .unwrap_or_default();
    files.into_iter().map(|file| (file.path, Some(file.used))).collect()
}

/// The entries of the files that are still there; their folders show in the location column.
fn collected(files: Vec<Collected>, limit: usize) -> Vec<FileEntry> {
    let entries = files.into_iter().filter(|(path, used)| used.is_none() || path.exists());
    let entries = entries.filter_map(|(path, used)| {
        let mut entry = LocalFs::entry_for(&path).ok()?;
        entry.mtime = used.unwrap_or(entry.mtime);
        Some(entry)
    });
    entries.take(limit).collect()
}
