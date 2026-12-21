//! The background walk of a recursive search: names, filters and contents.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use mykrut_core::{
    FileEntry, LocalFs,
    search_filter::{DateFilter, KindFilter, SizeFilter, file_contains},
};
use walkdir::WalkDir;
use zelazo::app::Task;

use crate::model::Msg;

const MAX_RESULTS: usize = 5_000;
const BATCH: usize = 200;
const FLUSH_AFTER: Duration = Duration::from_millis(60);

/// What a search looks for, fixed when the walk starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Criteria {
    pub query: String,
    pub kind: KindFilter,
    pub date: DateFilter,
    pub size: SizeFilter,
    /// Also match text files whose contents hold the query.
    pub contents: bool,
}

impl Criteria {
    /// Nothing to look for: no query and no filter, so the results stay empty.
    pub fn is_empty(&self) -> bool {
        self.query.trim().is_empty()
            && self.kind == KindFilter::Any
            && self.date == DateFilter::Any
            && self.size == SizeFilter::Any
    }
}

struct Walk<'a> {
    root: &'a Path,
    needle: String,
    criteria: &'a Criteria,
    now: SystemTime,
}

impl Walk<'_> {
    fn hit(&self, item: &walkdir::DirEntry) -> Option<FileEntry> {
        let name_matches = item.file_name().to_string_lossy().to_lowercase().contains(&self.needle);
        let search_contents = self.criteria.contents && !self.needle.is_empty();
        if !name_matches && !search_contents {
            return None;
        }
        let mut entry = LocalFs::entry_for(item.path()).ok()?;
        if !self.criteria.kind.matches(&entry)
            || !self.criteria.size.matches(&entry)
            || !self.criteria.date.matches(entry.mtime, self.now)
        {
            return None;
        }
        if !name_matches && (entry.is_dir() || !file_contains(item.path(), &self.needle)) {
            return None;
        }
        entry.display_name = item
            .path()
            .strip_prefix(self.root)
            .map_or_else(|_| entry.display_name.clone(), |p| p.display().to_string());
        Some(entry)
    }
}

fn walk(
    root: &Path,
    criteria: &Criteria,
    show_hidden: bool,
    generation: &AtomicU64,
    mine: u64,
    send: &dyn Fn(Vec<FileEntry>),
) {
    let walk = Walk {
        root,
        needle: criteria.query.trim().to_lowercase(),
        criteria,
        now: SystemTime::now(),
    };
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
        let Some(entry) = walk.hit(&item) else {
            continue;
        };
        batch.push(entry);
        found += 1;
        if batch.len() >= BATCH || last.elapsed() > FLUSH_AFTER {
            send(std::mem::take(&mut batch));
            last = Instant::now();
        }
    }
    if generation.load(Ordering::Acquire) == mine && !batch.is_empty() {
        send(batch);
    }
}

pub fn spawn_walk(
    root: PathBuf,
    criteria: Criteria,
    hidden: bool,
    generation: Arc<AtomicU64>,
    mine: u64,
    tab: u64,
) -> Task<Msg> {
    Task::stream(move |sender| {
        walk(&root, &criteria, hidden, &generation, mine, &|hits| {
            sender.send(Msg::SearchBatch {
                tab,
                generation: mine,
                hits,
            });
        });
        Msg::SearchDone { tab, generation: mine }
    })
}
