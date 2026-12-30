//! The scratch root shared by the integration tests on real folders.
#![allow(clippy::unwrap_used, dead_code)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The canonical `tmp/test_out/core_it` of the workspace. The first call in a process removes the folders left
/// there by test processes that are gone (failed tests keep theirs, and those add up to gigabytes over a day).
pub fn root() -> &'static Path {
    ROOT.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/core_it");
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        remove_stale(&root);
        root
    })
}

/// A fresh folder `<name>-<pid>-<n>` below `base`.
pub fn scratch_in(base: &Path, name: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!("{name}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fresh folder below [`root`].
pub fn scratch(name: &str) -> PathBuf {
    scratch_in(root(), name)
}

fn remove_stale(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = owner_pid(&name.to_string_lossy()) else {
            continue;
        };
        if Path::new("/proc").join(pid.to_string()).exists() {
            continue;
        }
        let path = entry.path();
        if fs::remove_dir_all(&path).is_err() {
            // tests leave read-only and unreadable folders behind
            make_writable(&path);
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// The pid in `<name>-<pid>-<n>` or `<name>-<pid>`.
fn owner_pid(name: &str) -> Option<u32> {
    let mut parts = name.rsplit('-');
    let last = parts.next()?.parse().ok()?;
    match parts.next().and_then(|p| p.parse().ok()) {
        Some(pid) => Some(pid),
        None => Some(last),
    }
}

fn make_writable(dir: &Path) {
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o755));
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            make_writable(&entry.path());
        }
    }
}
