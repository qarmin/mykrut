use std::{collections::BTreeSet, path::PathBuf, time::Duration};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;
use zelazo::app::{Inbox, Task};

use crate::model::{FileManager, Msg};

const DEBOUNCE: Duration = Duration::from_millis(300);
/// A folder this big reloads at most this often while it keeps changing (a listing of it takes a while).
const BIG_FOLDER_DEBOUNCE: Duration = Duration::from_secs(2);
const BIG_FOLDER: usize = 5000;

/// Opening or reading a file (thumbnails, type sniffing, previews) changes nothing shown, and would reload forever.
fn changes_listing(kind: notify::EventKind) -> bool {
    use notify::event::{EventKind, MetadataKind, ModifyKind};
    !matches!(
        kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime))
    )
}

/// Non-recursive watches on the folders shown in the tabs while automatic refresh is on (the default).
#[derive(Default)]
pub struct Watch {
    handle: Option<RecommendedWatcher>,
    paths: BTreeSet<PathBuf>,
}

impl Watch {
    fn set(&mut self, wanted: BTreeSet<PathBuf>, inbox: &Inbox<Msg>) {
        if self.handle.is_some() && wanted == self.paths {
            return;
        }
        self.handle = None;
        if wanted.is_empty() {
            self.paths = wanted;
            return;
        }
        let sender = inbox.clone();
        let created = RecommendedWatcher::new(
            move |event: notify::Result<notify::Event>| match event {
                Ok(event) if !changes_listing(event.kind) => {}
                Ok(event) => {
                    for path in event.paths {
                        if let Some(dir) = path.parent() {
                            sender.send(Msg::WatchChanged(dir.to_path_buf()));
                        }
                    }
                }
                Err(e) => warn!(error = %e, "watcher error"),
            },
            notify::Config::default(),
        );
        match created {
            Ok(mut watcher) => {
                for path in &wanted {
                    if let Err(e) = watcher.watch(path, RecursiveMode::NonRecursive) {
                        warn!(error = %e, path = %path.display(), "cannot watch");
                    }
                }
                self.handle = Some(watcher);
            }
            Err(e) => warn!(error = %e, "cannot start the watcher"),
        }
        self.paths = wanted;
    }
}

impl FileManager {
    pub(crate) fn sync_watch(&mut self) {
        let wanted = if self.auto_refresh {
            self.tabs.iter().map(|t| t.current.clone()).collect()
        } else {
            BTreeSet::new()
        };
        self.watch.set(wanted, &self.inbox);
    }

    pub(crate) fn apply_watch(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SetAutoRefresh(value) => {
                self.auto_refresh = value;
                self.watch_dirty.clear();
                self.persist();
                self.sync_watch();
            }
            Msg::WatchChanged(dir) => {
                let Some(len) = self.tabs.iter().find(|t| t.current == dir).map(crate::tab::Tab::len) else {
                    return Task::none();
                };
                // one reload per burst, scheduled by its first event: a file written for minutes still shows its growth
                let scheduled = !self.watch_dirty.is_empty();
                if self.auto_refresh && self.watch_dirty.insert(dir) && !scheduled {
                    let delay = if len > BIG_FOLDER {
                        BIG_FOLDER_DEBOUNCE
                    } else {
                        DEBOUNCE
                    };
                    return Task::timer("watch-refresh", delay, Msg::WatchRefresh);
                }
            }
            Msg::WatchRefresh => {
                let dirty = std::mem::take(&mut self.watch_dirty);
                if !self.auto_refresh {
                    return Task::none();
                }
                // a listing still running is not restarted (a big folder that keeps changing would never finish)
                let (busy, ready): (Vec<_>, Vec<_>) = self
                    .tabs
                    .iter_mut()
                    .filter(|t| dirty.contains(&t.current) && t.search.is_none())
                    .partition(|t| t.loading);
                let mut tasks: Vec<_> = ready.into_iter().map(crate::tab::Tab::reload_quietly).collect();
                if !busy.is_empty() {
                    self.watch_dirty.extend(busy.into_iter().map(|t| t.current.clone()));
                    tasks.push(Task::timer("watch-refresh", BIG_FOLDER_DEBOUNCE, Msg::WatchRefresh));
                }
                return Task::batch(tasks);
            }
            _ => {}
        }
        Task::none()
    }
}
