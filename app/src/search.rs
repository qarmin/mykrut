use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use mykrut_core::{FileEntry, LocalFs};
use walkdir::WalkDir;
use zelazo::{
    app::{Element, Inbox, Space, Task, ViewCx},
    widgets::{ElementExt, button, muted, row, text_input},
};

use crate::{
    model::{FileManager, Msg},
    view::fill,
};

const DEBOUNCE: Duration = Duration::from_millis(250);
const MAX_RESULTS: usize = 5_000;
const BATCH: usize = 200;

pub struct Search {
    pub query: String,
    pub generation: Arc<AtomicU64>,
    pub searching: bool,
    /// The folder listing that was replaced by the results.
    pub stash: Vec<FileEntry>,
}

impl Search {
    pub fn new(stash: Vec<FileEntry>) -> Self {
        Self {
            query: String::new(),
            generation: Arc::new(AtomicU64::new(0)),
            searching: false,
            stash,
        }
    }
}

fn walk(
    root: &std::path::Path,
    query: &str,
    show_hidden: bool,
    generation: &AtomicU64,
    mine: u64,
    send: &dyn Fn(Vec<FileEntry>),
) {
    let needle = query.to_lowercase();
    let mut batch = Vec::new();
    let mut found = 0usize;
    let mut last = Instant::now();
    let walker = WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| show_hidden || !e.file_name().to_string_lossy().starts_with('.'));
    for item in walker.filter_map(Result::ok) {
        if generation.load(Ordering::Acquire) != mine || found >= MAX_RESULTS {
            break;
        }
        if !item.file_name().to_string_lossy().to_lowercase().contains(&needle) {
            continue;
        }
        let Ok(mut entry) = LocalFs::entry_for(item.path()) else {
            continue;
        };
        entry.display_name = item
            .path()
            .strip_prefix(root)
            .map_or_else(|_| entry.display_name.clone(), |p| p.display().to_string());
        batch.push(entry);
        found += 1;
        if batch.len() >= BATCH || (last.elapsed() > Duration::from_millis(60) && !batch.is_empty()) {
            send(std::mem::take(&mut batch));
            last = Instant::now();
        }
    }
    if generation.load(Ordering::Acquire) == mine && !batch.is_empty() {
        send(batch);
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

    pub(crate) fn close_search(&mut self) {
        let (hidden, key, descending) = (self.show_hidden, self.sort_key, self.descending);
        let tab = self.tab_mut();
        if let Some(search) = tab.search.take() {
            search.generation.fetch_add(1, Ordering::AcqRel);
            tab.all = search.stash;
            tab.selected.clear();
            tab.rebuild(hidden, key, descending);
        }
    }

    pub(crate) fn apply_search(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SearchOpen => return self.open_search(),
            Msg::SearchClose => self.close_search(),
            Msg::SearchEdited(text) => {
                let (hidden, key, descending) = (self.show_hidden, self.sort_key, self.descending);
                let tab = self.tab_mut();
                let Some(search) = &mut tab.search else {
                    return Task::none();
                };
                search.query = text;
                let generation = search.generation.fetch_add(1, Ordering::AcqRel) + 1;
                search.searching = !search.query.trim().is_empty();
                tab.all.clear();
                tab.rebuild(hidden, key, descending);
                let id = tab.id;
                if search_is_empty(tab) {
                    return Task::none();
                }
                return Task::timer("search-debounce", DEBOUNCE, Msg::SearchStart { tab: id, generation });
            }
            Msg::SearchStart { tab, generation } => {
                let hidden = self.show_hidden;
                let inbox = self.inbox.clone();
                if let Some(t) = self.tabs.iter().find(|t| t.id == tab)
                    && let Some(search) = &t.search
                    && search.generation.load(Ordering::Acquire) == generation
                {
                    spawn_walk(
                        t.current.clone(),
                        search.query.trim().to_owned(),
                        hidden,
                        search.generation.clone(),
                        generation,
                        tab,
                        inbox,
                    );
                }
            }
            Msg::SearchBatch { tab, generation, hits } => {
                let (hidden, key, descending) = (self.show_hidden, self.sort_key, self.descending);
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab)
                    && t.search
                        .as_ref()
                        .is_some_and(|s| s.generation.load(Ordering::Acquire) == generation)
                {
                    let mut hits = hits;
                    mykrut_core::trash_io::apply_deletion_times(&mut hits);
                    t.all.extend(hits);
                    t.rebuild(hidden, key, descending);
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

    pub(crate) fn search_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(search) = &self.tab().search else {
            return Element::container("no-search");
        };
        let status = if search.searching {
            format!("searching... {} found", self.tab().len())
        } else {
            format!("{} found", self.tab().len())
        };
        row(
            cx,
            "search-bar",
            Space::Sm,
            [
                fill(
                    text_input(cx, "search", "Search in this folder and below", search.query.clone())
                        .build()
                        .on_input(Msg::SearchEdited),
                ),
                muted("search-status", status),
                button(cx, "search-close", "Close").ghost().on_press(Msg::SearchClose),
            ],
        )
    }
}

fn search_is_empty(tab: &crate::tab::Tab) -> bool {
    tab.search.as_ref().is_none_or(|s| s.query.trim().is_empty())
}

fn spawn_walk(
    root: std::path::PathBuf,
    query: String,
    hidden: bool,
    generation: Arc<AtomicU64>,
    mine: u64,
    tab: u64,
    inbox: Inbox<Msg>,
) {
    std::thread::spawn(move || {
        walk(&root, &query, hidden, &generation, mine, &|hits| {
            inbox.send(Msg::SearchBatch {
                tab,
                generation: mine,
                hits,
            });
        });
        inbox.send(Msg::SearchDone { tab, generation: mine });
    });
}
