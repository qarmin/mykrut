//! Creation and access times of listed entries (for the Created and Accessed columns).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::{
    fs::{self, File, FileTimes},
    time::{Duration, SystemTime},
};

mod common;

use mykrut_core::{FileEntry, Location, local_fs::LocalFs};

const ACCESSED_SECS: u64 = 1_000_000_000;
const MODIFIED_SECS: u64 = 1_100_000_000;
/// Birth time has a filesystem granularity and the clock may step a little between the checks.
const SLACK: Duration = Duration::from_secs(2);

fn named<'a>(entries: &'a [FileEntry], name: &str) -> &'a FileEntry {
    entries.iter().find(|e| e.name() == name).unwrap()
}

#[tokio::test]
async fn every_listing_reports_the_access_time_and_the_birth_time() {
    let dir = common::scratch("listing_times");
    let before = SystemTime::now() - SLACK;
    let path = dir.join("a.txt");
    fs::write(&path, b"x").unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    let after = SystemTime::now() + SLACK;
    let accessed = SystemTime::UNIX_EPOCH + Duration::from_secs(ACCESSED_SECS);
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(MODIFIED_SECS);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(FileTimes::new().set_accessed(accessed).set_modified(modified))
        .unwrap();
    let birth_known = fs::metadata(&path).unwrap().created().is_ok();

    let listings = [
        LocalFs::list_sync(&dir).unwrap(),
        LocalFs::list_streaming(&dir, 1, |_| {}).unwrap().entries,
        LocalFs::list(&Location::Local(dir.clone())).await.unwrap(),
        vec![LocalFs::entry_for(&path).unwrap()],
    ];
    for entries in &listings {
        let file = named(entries, "a.txt");
        assert_eq!(file.accessed, accessed);
        assert_eq!(file.mtime, modified);
        assert_eq!(file.created.is_some(), birth_known);
        if let Some(created) = file.created {
            assert!(before <= created && created <= after, "{created:?}");
        }
    }
    let sub = named(&listings[0], "sub");
    assert_eq!(sub.created.is_some(), birth_known);
    fs::remove_dir_all(&dir).unwrap();
}
