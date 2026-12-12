use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;
use zelazo::app::{Inbox, Task};

use crate::model::{FileManager, Msg};

const DEBOUNCE: Duration = Duration::from_millis(300);

/// Non-recursive watches on the folders shown in the tabs; off unless auto refresh is enabled.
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
                if self.auto_refresh && self.tabs.iter().any(|t| t.current == dir) {
                    self.watch_dirty.insert(dir);
                    return Task::timer("watch-refresh", DEBOUNCE, Msg::WatchRefresh);
                }
            }
            Msg::WatchRefresh => {
                let dirty = std::mem::take(&mut self.watch_dirty);
                if !self.auto_refresh {
                    return Task::none();
                }
                let tasks: Vec<_> = self
                    .tabs
                    .iter_mut()
                    .filter(|t| dirty.contains(&t.current) && t.search.is_none())
                    .map(crate::tab::Tab::load)
                    .collect();
                return Task::batch(tasks);
            }
            _ => {}
        }
        Task::none()
    }
}
