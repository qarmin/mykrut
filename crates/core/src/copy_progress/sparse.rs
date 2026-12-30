//! The data ranges of a sparse file, so a copy writes only them and keeps the holes (a VM disk image of 100 GB with
//! 2 GB of data stays 2 GB on disk), as `cp` does.

use std::{
    fs::File,
    os::unix::{fs::MetadataExt, io::AsRawFd},
};

/// `st_blocks` counts 512-byte units whatever the file system's block size.
const BLOCK_UNIT: u64 = 512;

/// A range with data; `end: None` means up to the end of the file, however long it is by then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Segment {
    pub start: u64,
    pub end: Option<u64>,
}

const WHOLE: Segment = Segment { start: 0, end: None };

/// The data ranges of `file`, or the whole file when it has no holes or the file system cannot tell
/// (`SEEK_DATA` unsupported).
pub(super) fn data_segments(file: &File) -> Vec<Segment> {
    let Ok(meta) = file.metadata() else {
        return vec![WHOLE];
    };
    let len = meta.len();
    if meta.blocks().saturating_mul(BLOCK_UNIT) >= len {
        return vec![WHOLE];
    }
    let fd = file.as_raw_fd();
    let mut segments = Vec::new();
    let mut pos = 0;
    while pos < len {
        let Some(start) = seek(fd, pos, libc::SEEK_DATA) else {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::ENXIO) {
                break;
            }
            return vec![WHOLE];
        };
        let Some(end) = seek(fd, start, libc::SEEK_HOLE) else {
            return vec![WHOLE];
        };
        segments.push(Segment { start, end: Some(end) });
        pos = end;
    }
    segments
}

fn seek(fd: i32, offset: u64, whence: i32) -> Option<u64> {
    let offset = i64::try_from(offset).ok()?;
    // SAFETY: lseek on a file descriptor owned by a live `File`; it only moves that descriptor's offset.
    let at = unsafe { libc::lseek(fd, offset, whence) };
    u64::try_from(at).ok()
}
