//! Refusing a copy that cannot fit before any byte is written, as Nautilus does, instead of failing file by file
//! once the disk is full.

use std::{
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

use super::{CancelFlag, Op, prescan};
use crate::disk_space;

/// File systems where a copy within the same file system shares the data (`copy_file_range` reflinks).
const REFLINK_MAGICS: [i64; 2] = [0x9123_683E /* btrfs */, 0x5846_5342 /* XFS */];
/// `MSDOS_SUPER_MAGIC`, the kernel's vfat and msdos; exFAT has no such limit.
const FAT_MAGIC: i64 = 0x4d44;
/// FAT stores the size of a file in 32 bits.
const FAT_MAX_FILE_LEN: u64 = u32::MAX as u64;
const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
const UNIT_STEP: f64 = 1000.0;

/// `Some((needed, free))` when the data that must be written into `dest_dir` is more than its free space. Moves
/// within one file system and copies that reflink write nothing; `bytes_total` is the prescan of all `srcs`.
pub(super) fn shortfall(
    srcs: &[PathBuf],
    dest_dir: &Path,
    op: Op,
    bytes_total: u64,
    cancel: &CancelFlag,
) -> Option<(u64, u64)> {
    let dest_dev = std::fs::metadata(dest_dir).ok()?.dev();
    let reflinks = fs_magic(dest_dir).is_some_and(|m| REFLINK_MAGICS.contains(&m));
    let writes_data = |src: &PathBuf| {
        let same_fs = std::fs::symlink_metadata(src).is_ok_and(|m| m.dev() == dest_dev);
        !same_fs || (op == Op::Copy && !reflinks)
    };
    let written: Vec<PathBuf> = srcs.iter().filter(|s| writes_data(s)).cloned().collect();
    let needed = if written.len() == srcs.len() {
        bytes_total
    } else {
        prescan(&written, cancel).1
    };
    let free = disk_space::query(dest_dir)?.free;
    (needed > free).then_some((needed, free))
}

/// The largest file `dest_dir`'s file system holds, when that is less than any disk: Nautilus refuses such a file
/// before writing it, instead of failing after 4 GiB.
pub(super) fn max_file_len(dest_dir: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(max) = FORCE_MAX_FILE_LEN.get() {
        return Some(max);
    }
    (fs_magic(dest_dir)? == FAT_MAGIC).then_some(FAT_MAX_FILE_LEN)
}

#[cfg(test)]
thread_local! {
    /// Makes every destination on this thread act as a file system with this file size limit, to test FAT.
    pub(super) static FORCE_MAX_FILE_LEN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn fs_magic(path: &Path) -> Option<i64> {
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statfs` is plain old data, all-zero is a valid value before the call fills it.
    let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: a NUL-terminated path and a writable struct; the result is checked before reading.
    let rc = unsafe { libc::statfs(c_path.as_ptr(), &raw mut fs) };
    #[expect(
        clippy::useless_conversion,
        reason = "f_type is i64 on x86_64 and aarch64 but narrower on some targets"
    )]
    (rc == 0).then(|| i64::from(fs.f_type))
}

/// Decimal units, as file managers show sizes: `1.5 GB`.
pub(super) fn human(bytes: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "a size shown with one decimal")]
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= UNIT_STEP && unit + 1 < UNITS.len() {
        value /= UNIT_STEP;
        unit += 1;
    }
    let name = UNITS.get(unit).copied().unwrap_or_default();
    if unit == 0 {
        format!("{bytes} {name}")
    } else {
        format!("{value:.1} {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_a_file_manager() {
        assert_eq!(human(999), "999 B");
        assert_eq!(human(1_500_000_000), "1.5 GB");
        assert_eq!(human(2_000), "2.0 kB");
    }
}
