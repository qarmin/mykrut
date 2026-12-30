//! Reading what is on a server on a thread of its own. The pool has few threads, and one that waits for a server that
//! is gone never comes back: a few of them, and no folder of this machine would be listed any more.

use std::path::{Path, PathBuf};

use zelazo::app::{Sender, Task};

use crate::{model::Msg, mount_table::MountTable};

/// [`Task::stream`] for work that reads `path`.
pub fn stream(path: PathBuf, work: impl FnOnce(&Path, &Sender<Msg>) -> Msg + Send + 'static) -> Task<Msg> {
    Task::stream(move |sender| {
        if !MountTable::read().on_server(&path) {
            return work(&path, &sender);
        }
        std::thread::spawn(move || {
            let last = work(&path, &sender);
            sender.send(last);
        });
        Msg::WentApart
    })
}

/// [`Task::run`] for work that reads `path`.
pub fn run(path: PathBuf, work: impl FnOnce(&Path) -> Msg + Send + 'static) -> Task<Msg> {
    stream(path, move |path, _| work(path))
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc, Mutex,
        mpsc::{Receiver, channel},
    };

    use zelazo::{
        app::{App, Element, ViewCx},
        test::Harness,
    };

    use super::*;
    use crate::{
        mount_table::SERVER_IN_TEST,
        tests::{fixture, harness, wait_for},
    };

    #[test]
    fn a_folder_of_a_server_is_listed_as_any_other() {
        let dir = fixture("apart");
        let sub = dir.join("sub");
        std::fs::write(sub.join("far.txt"), "far").unwrap();
        SERVER_IN_TEST.set(Some(sub.clone()));
        let mut h = harness(&dir);
        h.send(Msg::Go(sub));
        wait_for(&mut h, "the listing of the server", |app| {
            !app.tab().loading && app.tab().entries().any(|entry| entry.name() == "far.txt")
        });
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        SERVER_IN_TEST.set(None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Asks a server that does not answer until `held` hears something.
    struct Asking {
        held: Arc<Mutex<Receiver<()>>>,
        answered: bool,
    }

    impl App for Asking {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            if msg != Msg::Refresh {
                self.answered |= msg == Msg::Home;
                return Task::none();
            }
            let held = Arc::clone(&self.held);
            run("/server/folder".into(), move |_| {
                let _ = held.lock().unwrap().recv();
                Msg::Home
            })
        }

        fn view(&self, _: &ViewCx) -> Element<Msg> {
            Element::container("root")
        }
    }

    #[test]
    fn a_server_that_hangs_holds_no_thread_of_the_pool() {
        SERVER_IN_TEST.set(Some("/server".into()));
        let (release, held) = channel();
        let mut h = Harness::new(Asking {
            held: Arc::new(Mutex::new(held)),
            answered: false,
        });
        // the harness runs the work of the pool itself: on a thread of the pool this would never return
        h.send(Msg::Refresh);
        h.settle();
        assert!(!h.app().answered);
        release.send(()).unwrap();
        assert!(h.wait_until(std::time::Duration::from_secs(20), |app| app.answered));
        SERVER_IN_TEST.set(None);
    }
}
