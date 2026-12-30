//! Config files written on a worker: a safe write waits for the disk (`fsync`), 0.1 s and more on a busy one, too long
//! for a frame. Of several versions of a file that wait only the last one is written, so a drag that saves its every
//! step costs a few writes.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
};

/// Files whose last version is not on the disk yet.
static WAITING: Mutex<BTreeMap<PathBuf, Arc<str>>> = Mutex::new(BTreeMap::new());
static CHANGED: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, BTreeMap<PathBuf, Arc<str>>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait(guard: MutexGuard<'static, BTreeMap<PathBuf, Arc<str>>>) -> MutexGuard<'static, BTreeMap<PathBuf, Arc<str>>> {
    CHANGED.wait(guard).unwrap_or_else(PoisonError::into_inner)
}

/// Writes `text` to `path` soon; the folder has to exist.
pub fn write(path: PathBuf, text: String) {
    static WORKER: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let worker = std::thread::Builder::new().name("config-writer".to_owned());
        worker.spawn(work).is_ok()
    });
    if *WORKER {
        lock().insert(path, text.into());
        CHANGED.notify_all();
    } else {
        save(&path, &text);
    }
}

/// What [`write`] was given for `path` and has not written yet: newer than the file.
pub fn waiting(path: &Path) -> Option<Arc<str>> {
    lock().get(path).cloned()
}

/// Returns once everything given to [`write`] is on the disk: before the process ends or another one reads the files.
pub fn flush() {
    let mut files = lock();
    while !files.is_empty() {
        files = wait(files);
    }
}

fn save(path: &Path, text: &str) {
    if let Err(e) = crate::fs_atomic::write_atomic(path, text.as_bytes()) {
        tracing::warn!(error = %e, path = %path.display(), "could not write the file");
    }
}

fn work() {
    let mut files = lock();
    loop {
        let Some((path, text)) = files.first_key_value().map(|(p, t)| (p.clone(), t.clone())) else {
            files = wait(files);
            continue;
        };
        drop(files);
        save(&path, &text);
        files = lock();
        // a newer version may have come meanwhile
        if files.get(&path).is_some_and(|last| Arc::ptr_eq(last, &text)) {
            files.remove(&path);
            CHANGED.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_version_is_read_at_once_and_ends_on_the_disk() {
        let dir = crate::tests::fixture("write-later");
        let path = dir.join("settings.toml");
        for i in 0..50 {
            write(path.clone(), format!("version {i}"));
            let now = waiting(&path).map_or_else(|| std::fs::read_to_string(&path).unwrap(), |text| text.to_string());
            assert_eq!(now, format!("version {i}"));
        }
        flush();
        assert_eq!(waiting(&path), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "version 49");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
