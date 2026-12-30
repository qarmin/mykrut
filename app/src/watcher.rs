use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, SystemTime},
};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;
use zelazo::app::{Inbox, Task};

use crate::{
    expand::list_task,
    model::{FileManager, Msg},
    mount_table::MountTable,
    side_tree::TreeMsg,
    tab::Tab,
};

const DEBOUNCE: Duration = Duration::from_millis(300);
/// A folder this big reloads at most this often while it keeps changing (a listing of it takes a while).
const BIG_FOLDER_DEBOUNCE: Duration = Duration::from_secs(2);
const BIG_FOLDER: usize = 5000;

/// Opening or reading a file (thumbnails, type sniffing, previews) changes nothing shown, and would reload forever.
pub fn changes_listing(kind: notify::EventKind) -> bool {
    use notify::event::{EventKind, MetadataKind, ModifyKind};
    !matches!(
        kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime))
    )
}

/// Non-recursive watches on the folders shown in the tabs while automatic refresh is on (the default). They are set on
/// threads of their own: on a server that does not answer that can take for ever, so servers have one apart from disks.
#[derive(Default)]
pub struct Watch {
    disks: Worker,
    servers: Worker,
    paths: BTreeSet<PathBuf>,
    /// The folders whose watch began, with the time of their last change then, until a listing was compared with it.
    begun: BTreeMap<PathBuf, Option<SystemTime>>,
    #[cfg(test)]
    on: BTreeSet<PathBuf>,
}

#[derive(Default)]
struct Worker {
    orders: Option<Sender<Order>>,
    paths: BTreeSet<PathBuf>,
}

impl Worker {
    fn set(&mut self, wanted: BTreeSet<PathBuf>, inbox: &Inbox<Msg>) {
        let left = self.paths.difference(&wanted).cloned().map(Order::Leave);
        let new = wanted.difference(&self.paths).cloned().map(Order::Watch);
        let orders: Vec<_> = left.chain(new).collect();
        self.paths = wanted;
        if self.paths.is_empty() {
            // ends the thread, and with it every watch
            self.orders = None;
            return;
        }
        for order in orders {
            let worker = self.orders.get_or_insert_with(|| {
                let (sender, orders) = channel();
                let inbox = inbox.clone();
                #[cfg(test)]
                let held = HOLD_NEXT_WORKER.take();
                std::thread::spawn(move || {
                    #[cfg(test)]
                    let _ = held.map(|held| held.recv());
                    work(&orders, &inbox);
                });
                sender
            });
            if worker.send(order).is_err() {
                return;
            }
        }
    }

    fn lost(&mut self, folder: &Path) {
        self.paths.remove(folder);
    }
}

enum Order {
    Watch(PathBuf),
    Leave(PathBuf),
}

pub fn changed_at(folder: &Path) -> Option<SystemTime> {
    std::fs::metadata(folder).and_then(|m| m.modified()).ok()
}

fn report(event: &notify::Event, inbox: &Inbox<Msg>) {
    use notify::event::{EventKind, ModifyKind};
    if !changes_listing(event.kind) {
        return;
    }
    let moved_or_gone = matches!(
        event.kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    for path in &event.paths {
        if moved_or_gone {
            // also of the watched folder itself
            inbox.send(Msg::WatchLost(path.clone()));
        }
        if let Some(dir) = path.parent() {
            if moved_or_gone || matches!(event.kind, EventKind::Create(_)) {
                inbox.send(Msg::Tree(TreeMsg::Changed(dir.to_path_buf())));
            }
            inbox.send(Msg::WatchChanged(dir.to_path_buf()));
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The next worker started waits for this before its first order, as on a server that does not answer.
    pub static HOLD_NEXT_WORKER: std::cell::Cell<Option<Receiver<()>>> = const { std::cell::Cell::new(None) };
}

fn work(orders: &Receiver<Order>, inbox: &Inbox<Msg>) {
    let sender = inbox.clone();
    let created = RecommendedWatcher::new(
        move |event: notify::Result<notify::Event>| match event {
            Ok(event) => report(&event, &sender),
            Err(e) => warn!(error = %e, "watcher error"),
        },
        notify::Config::default(),
    );
    let mut watcher = match created {
        Ok(watcher) => watcher,
        Err(e) => {
            warn!(error = %e, "cannot start the watcher");
            return;
        }
    };
    for order in orders {
        match order {
            Order::Watch(path) => match watcher.watch(&path, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    let changed = changed_at(&path);
                    inbox.send(Msg::WatchBegun(path, changed));
                }
                Err(e) => warn!(error = %e, path = %path.display(), "cannot watch"),
            },
            // a folder that is gone has no watch any more
            Order::Leave(path) => drop(watcher.unwatch(&path)),
        }
    }
}

impl Watch {
    #[cfg(test)]
    pub fn is_on(&self, folder: &Path) -> bool {
        self.on.contains(folder)
    }

    fn set(&mut self, wanted: BTreeSet<PathBuf>, inbox: &Inbox<Msg>) {
        if wanted == self.paths {
            return;
        }
        for path in self.paths.difference(&wanted) {
            #[cfg(test)]
            self.on.remove(path);
            self.begun.remove(path);
        }
        self.paths.clone_from(&wanted);
        let table = MountTable::read();
        let (servers, disks) = wanted.into_iter().partition(|path| table.on_server(path));
        self.disks.set(disks, inbox);
        self.servers.set(servers, inbox);
    }

    /// Whether `folder` was watched; its watch is gone.
    fn lost(&mut self, folder: &Path) -> bool {
        self.disks.lost(folder);
        self.servers.lost(folder);
        #[cfg(test)]
        self.on.remove(folder);
        self.paths.remove(folder)
    }
}

impl FileManager {
    pub(crate) fn sync_watch(&mut self) {
        let wanted = if self.auto_refresh {
            self.tabs
                .iter()
                .flat_map(|t| t.expanded.iter().chain([&t.current]))
                .chain(self.side_tree.to_watch())
                .cloned()
                .collect()
        } else {
            BTreeSet::new()
        };
        self.watch.set(wanted, &self.inbox);
    }

    /// The folder of a listing that ended was changed after the listing began and before its watch did: nobody
    /// reported it, and the listing may or may not hold it.
    pub(crate) fn missed_change(&mut self, tab: u64) -> Task<Msg> {
        let Some(tab) = self.tabs.iter().find(|t| t.id == tab && !t.loading) else {
            return Task::none();
        };
        let (folder, listed) = (tab.current.clone(), tab.changed);
        match self.watch.begun.remove(&folder) {
            Some(watched) if watched != listed && listed.is_some() => self.apply_watch(Msg::WatchChanged(folder)),
            _ => Task::none(),
        }
    }

    pub(crate) fn apply_watch(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SetAutoRefresh(value) => {
                self.auto_refresh = value;
                self.watch_dirty.clear();
                self.persist();
                self.sync_watch();
            }
            Msg::ListingBegun { tab, token, changed } => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab && t.listing_token == token) {
                    tab.changed = changed;
                }
                return Task::keep_view();
            }
            Msg::WatchBegun(dir, changed) => {
                let listed = self.tabs.iter().find(|t| t.current == dir).map(|t| t.id);
                #[cfg(test)]
                self.watch.on.insert(dir.clone());
                self.watch.begun.insert(dir, changed);
                let missed = listed.map_or_else(Task::none, |tab| self.missed_change(tab));
                return Task::batch([missed, Task::keep_view()]);
            }
            Msg::WatchLost(dir) => {
                if self.watch.lost(&dir) {
                    // the watch went with the folder; one made anew under the same name gets its own
                    self.sync_watch();
                    return self.apply_watch(Msg::WatchChanged(dir));
                }
            }
            Msg::WatchChanged(dir) => {
                let shows = |t: &&Tab| t.current == dir || t.is_expanded(&dir);
                let Some(len) = self.tabs.iter().find(shows).map(Tab::len) else {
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
                let mut tasks: Vec<_> = ready.into_iter().map(Tab::reload_quietly).collect();
                if !busy.is_empty() {
                    self.watch_dirty.extend(busy.into_iter().map(|t| t.current.clone()));
                    tasks.push(Task::timer("watch-refresh", BIG_FOLDER_DEBOUNCE, Msg::WatchRefresh));
                }
                for tab in self.tabs.iter().filter(|t| !t.loading) {
                    let inside = tab.expanded.iter().filter(|folder| dirty.contains(*folder));
                    tasks.extend(inside.map(|folder| list_task(tab.id, tab.listing_token, folder.clone())));
                }
                return Task::batch(tasks);
            }
            _ => {}
        }
        Task::none()
    }
}
