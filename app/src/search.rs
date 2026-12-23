use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use mykrut_core::{
    FileEntry, LocalFs,
    search_filter::{DateFilter, KindFilter, SizeFilter},
};
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    widgets::{DropdownState, ElementExt, button, checkbox, dropdown, muted, row, text_input},
};

use crate::{
    i18n::tr,
    listing::{Sort, SortKey},
    model::{FileManager, Msg},
    search_walk::{Criteria, spawn_walk},
    view::fill,
};

/// The recent files view shows at most this many, newest first.
const MAX_RECENT: usize = 500;

const DEBOUNCE: Duration = Duration::from_millis(250);
const KIND_WIDTH: f32 = 130.0;
const DATE_WIDTH: f32 = 140.0;
const SIZE_WIDTH: f32 = 160.0;

pub struct Search {
    /// A list of files from all over instead of a query (recent or starred files): no search field.
    pub collection: Option<CollectionView>,
    pub criteria: Criteria,
    pub kind_menu: DropdownState,
    pub date_menu: DropdownState,
    pub size_menu: DropdownState,
    pub generation: Arc<AtomicU64>,
    pub searching: bool,
    /// The folder listing that was replaced by the results.
    pub stash: Vec<FileEntry>,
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

/// A collection shown in a tab, with what it replaced to put back when it closes.
pub struct CollectionView {
    pub kind: Collection,
    pub folder_sort: Sort,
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
            stash,
        }
    }
}

impl FileManager {
    fn open_search(&mut self) -> Task<Msg> {
        let tab = self.tab_mut();
        if tab.search.is_none() {
            let stash = std::mem::take(&mut tab.all);
            tab.search = Some(Search::new(stash));
            tab.order.clear();
            tab.selected.clear();
            tab.folders = 0;
        }
        Task::focus("search")
    }

    pub(crate) fn collection(&self) -> Option<Collection> {
        self.tab().collection()
    }

    fn open_collection(&mut self, kind: Collection) -> Task<Msg> {
        self.close_search();
        let starred = self.starred.paths();
        let shown = self.shown();
        let tab = self.tab_mut();
        let mut search = Search::new(std::mem::take(&mut tab.all));
        search.collection = Some(CollectionView {
            kind,
            folder_sort: tab.sort,
        });
        search.searching = true;
        let generation = search.generation.fetch_add(1, Ordering::AcqRel) + 1;
        tab.search = Some(search);
        tab.sort = kind.sort();
        tab.selected.clear();
        tab.rebuild(&shown);
        let id = tab.id;
        Task::stream(move |sender| {
            let hits = match kind {
                Collection::Recent => recent_entries(read_recent()),
                Collection::Starred => starred.iter().filter_map(|path| collected_entry(path)).collect(),
            };
            sender.send(Msg::SearchBatch {
                tab: id,
                generation,
                hits,
            });
            Msg::SearchDone { tab: id, generation }
        })
    }

    /// Reads the list again, in the order it is shown in.
    pub(crate) fn refresh_collection(&mut self, kind: Collection) -> Task<Msg> {
        let sort = self.tab().sort;
        let task = self.open_collection(kind);
        self.tab_mut().sort = sort;
        task
    }

    pub(crate) fn close_search(&mut self) {
        let shown = self.shown();
        let tab = self.tab_mut();
        if let Some(search) = tab.search.take() {
            if let Some(view) = &search.collection {
                tab.sort = view.folder_sort;
            }
            search.generation.fetch_add(1, Ordering::AcqRel);
            tab.all = search.stash;
            tab.selected.clear();
            tab.rebuild(&shown);
        }
    }

    pub(crate) fn apply_search(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SearchOpen => return self.open_search(),
            Msg::ShowRecent => return self.open_collection(Collection::Recent),
            Msg::ShowStarred => return self.open_collection(Collection::Starred),
            Msg::SearchClose => self.close_search(),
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
                    t.rebuild(&shown);
                }
            }
            Msg::SearchDone { tab, generation } => {
                if let Some(s) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.id == tab)
                    .and_then(|t| t.search.as_mut())
                    && s.generation.load(Ordering::Acquire) == generation
                {
                    s.searching = false;
                }
            }
            _ => {}
        }
        Task::none()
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
        let searching = search.searching;
        tab.all.clear();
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

    pub(crate) fn search_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(search) = &self.tab().search else {
            return Element::container("no-search");
        };
        let found = self.tab().len() as u64;
        let status = if search.searching {
            crate::i18n::trn(found, "searching... {n} found", "searching... {n} found", &[])
        } else {
            crate::i18n::trn(found, "{n} found", "{n} found", &[])
        };
        if let Some(view) = &search.collection {
            let mut items = vec![
                fill(muted("collection-title", view.kind.title())),
                muted("search-status", crate::i18n::trn(found, "{n} file", "{n} files", &[])),
            ];
            if view.kind == Collection::Recent {
                items.push(
                    button(cx, "recent-clear", tr("Clear list"))
                        .ghost()
                        .disabled(self.tab().len() == 0)
                        .on_press(Msg::Recent(crate::recent_edit::RecentMsg::Clear))
                        .destructive(),
                );
            }
            items.push(
                button(cx, "search-close", tr("Close"))
                    .ghost()
                    .on_press(Msg::SearchClose),
            );
            return row(cx, "search-bar", Space::Sm, items);
        }
        row(
            cx,
            "search-bar",
            Space::Sm,
            [
                fill(
                    text_input(
                        cx,
                        "search",
                        tr("Search in this folder and below"),
                        search.criteria.query.clone(),
                    )
                    .build()
                    .on_input(Msg::SearchEdited),
                ),
                dropdown(
                    cx,
                    "search-kind",
                    tr("Type"),
                    &KindFilter::ALL.map(|k| tr(k.label()).to_owned()),
                    search.kind_menu,
                    KIND_WIDTH,
                    Msg::SearchKind,
                ),
                dropdown(
                    cx,
                    "search-date",
                    tr("Modified"),
                    &DateFilter::ALL.map(|d| tr(d.label()).to_owned()),
                    search.date_menu,
                    DATE_WIDTH,
                    Msg::SearchDate,
                ),
                dropdown(
                    cx,
                    "search-size",
                    tr("Size"),
                    &SizeFilter::ALL.map(|s| tr(s.label()).to_owned()),
                    search.size_menu,
                    SIZE_WIDTH,
                    Msg::SearchSize,
                ),
                checkbox(cx, "search-contents", tr("Contents"), search.criteria.contents)
                    .on_toggle(Msg::SearchContents),
                muted("search-status", status),
                button(cx, "search-close", tr("Close"))
                    .ghost()
                    .on_press(Msg::SearchClose),
            ],
        )
    }
}

fn read_recent() -> Vec<mykrut_core::recent::RecentFile> {
    mykrut_core::recent::list_path()
        .map(|list| mykrut_core::recent::read(&list, MAX_RECENT))
        .transpose()
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "recent files");
            None
        })
        .unwrap_or_default()
}

/// The entry of a file of a collection; its folder shows in the location column.
fn collected_entry(path: &std::path::Path) -> Option<FileEntry> {
    LocalFs::entry_for(path).ok()
}

/// Entries of the recent files, dated by their last use.
fn recent_entries(files: Vec<mykrut_core::recent::RecentFile>) -> Vec<FileEntry> {
    files
        .into_iter()
        .filter_map(|file| {
            let mut entry = collected_entry(&file.path)?;
            entry.mtime = file.used;
            Some(entry)
        })
        .collect()
}
