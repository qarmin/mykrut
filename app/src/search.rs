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
const SIZE_WIDTH: f32 = 140.0;

pub struct Search {
    /// The recently used files instead of a query: no search field, ordered by when they were used.
    pub recent: Option<RecentView>,
    pub criteria: Criteria,
    pub kind_menu: DropdownState,
    pub date_menu: DropdownState,
    pub size_menu: DropdownState,
    pub generation: Arc<AtomicU64>,
    pub searching: bool,
    /// The folder listing that was replaced by the results.
    pub stash: Vec<FileEntry>,
}

/// What the recent files view replaced, to put back when it closes.
pub struct RecentView {
    pub folder_sort: Sort,
}

impl Search {
    pub fn new(stash: Vec<FileEntry>) -> Self {
        Self {
            recent: None,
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

    fn open_recent(&mut self) -> Task<Msg> {
        self.close_search();
        let shown = self.shown();
        let tab = self.tab_mut();
        let mut search = Search::new(std::mem::take(&mut tab.all));
        search.recent = Some(RecentView { folder_sort: tab.sort });
        search.searching = true;
        let generation = search.generation.fetch_add(1, Ordering::AcqRel) + 1;
        tab.search = Some(search);
        tab.sort = Sort {
            key: SortKey::Modified,
            descending: true,
        };
        tab.selected.clear();
        tab.rebuild(shown);
        let id = tab.id;
        Task::stream(move |sender| {
            let files = mykrut_core::recent::list_path()
                .map(|list| mykrut_core::recent::read(&list, MAX_RECENT))
                .transpose()
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "recent files");
                    None
                })
                .unwrap_or_default();
            sender.send(Msg::SearchBatch {
                tab: id,
                generation,
                hits: recent_entries(files),
            });
            Msg::SearchDone { tab: id, generation }
        })
    }

    pub(crate) fn close_search(&mut self) {
        let shown = self.shown();
        let tab = self.tab_mut();
        if let Some(search) = tab.search.take() {
            if let Some(view) = &search.recent {
                tab.sort = view.folder_sort;
            }
            search.generation.fetch_add(1, Ordering::AcqRel);
            tab.all = search.stash;
            tab.selected.clear();
            tab.rebuild(shown);
        }
    }

    pub(crate) fn apply_search(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SearchOpen => return self.open_search(),
            Msg::ShowRecent => return self.open_recent(),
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
                    t.rebuild(shown);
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
        tab.rebuild(shown);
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
        let status = if search.searching {
            format!("searching... {} found", self.tab().len())
        } else {
            format!("{} found", self.tab().len())
        };
        if search.recent.is_some() {
            return row(
                cx,
                "search-bar",
                Space::Sm,
                [
                    fill(muted("recent-title", "Recently used files")),
                    muted("search-status", format!("{} files", self.tab().len())),
                    button(cx, "recent-clear", "Clear list")
                        .ghost()
                        .disabled(self.tab().len() == 0)
                        .on_press(Msg::Recent(crate::recent_edit::RecentMsg::Clear)),
                    button(cx, "search-close", "Close").ghost().on_press(Msg::SearchClose),
                ],
            );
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
                        "Search in this folder and below",
                        search.criteria.query.clone(),
                    )
                    .build()
                    .on_input(Msg::SearchEdited),
                ),
                dropdown(
                    cx,
                    "search-kind",
                    "Type",
                    &KindFilter::ALL.map(|k| k.label().to_owned()),
                    search.kind_menu,
                    KIND_WIDTH,
                    Msg::SearchKind,
                ),
                dropdown(
                    cx,
                    "search-date",
                    "Modified",
                    &DateFilter::ALL.map(|d| d.label().to_owned()),
                    search.date_menu,
                    DATE_WIDTH,
                    Msg::SearchDate,
                ),
                dropdown(
                    cx,
                    "search-size",
                    "Size",
                    &SizeFilter::ALL.map(|s| s.label().to_owned()),
                    search.size_menu,
                    SIZE_WIDTH,
                    Msg::SearchSize,
                ),
                checkbox(cx, "search-contents", "Contents", search.criteria.contents).on_toggle(Msg::SearchContents),
                muted("search-status", status),
                button(cx, "search-close", "Close").ghost().on_press(Msg::SearchClose),
            ],
        )
    }
}

/// Entries of the recent files, shown by their path with the home folder as `~` and dated by their last use.
fn recent_entries(files: Vec<mykrut_core::recent::RecentFile>) -> Vec<FileEntry> {
    let home = dirs::home_dir();
    files
        .into_iter()
        .filter_map(|file| {
            let mut entry = LocalFs::entry_for(&file.path).ok()?;
            entry.display_name = match home.as_deref().and_then(|h| file.path.strip_prefix(h).ok()) {
                Some(inside) => format!("~/{}", inside.display()),
                None => file.path.display().to_string(),
            };
            entry.mtime = file.used;
            Some(entry)
        })
        .collect()
}
