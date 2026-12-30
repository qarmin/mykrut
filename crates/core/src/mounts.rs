//! The mount table of this process.

use std::{
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

const MOUNTS: &str = "/proc/self/mounts";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// A device node, or a word such as `tmpfs`.
    pub source: PathBuf,
    pub point: PathBuf,
}

/// Every mount, in the order they were made; empty when the table cannot be read.
pub fn mounts() -> Vec<Mount> {
    parse(&std::fs::read(MOUNTS).unwrap_or_default())
}

/// The device node (`/dev/sdb1`) of the file system `path` is on; `None` for one without a device.
pub fn device_of(path: &Path) -> Option<PathBuf> {
    device_in(mounts(), path)
}

fn device_in(mounts: Vec<Mount>, path: &Path) -> Option<PathBuf> {
    mounts
        .into_iter()
        .filter(|mount| path.starts_with(&mount.point))
        // of two mounts on one point the later one hides the earlier, and `max_by_key` keeps the last
        .max_by_key(|mount| mount.point.components().count())
        .map(|mount| mount.source)
        .filter(|source| source.starts_with("/dev"))
}

/// The lines of a mount table, with its octal escapes (`\040` for a space) decoded.
pub(crate) fn parse(text: &[u8]) -> Vec<Mount> {
    let path = |field: &[u8]| PathBuf::from(OsString::from_vec(unescape_octal(field)));
    text.split(|&b| b == b'\n')
        .filter_map(|line| {
            let mut fields = line.split(|&b| b == b' ');
            Some(Mount {
                source: path(fields.next()?),
                point: path(fields.next()?),
            })
        })
        .collect()
}

fn unescape_octal(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut rest = field;
    while let Some((&b, tail)) = rest.split_first() {
        let code = tail
            .get(..3)
            .filter(|digits| b == b'\\' && digits.iter().all(|d| (b'0'..=b'7').contains(d)))
            .and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 8).ok());
        if let Some(byte) = code {
            out.push(byte);
            rest = tail.get(3..).unwrap_or_default();
        } else {
            out.push(b);
            rest = tail;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_lines_decode_spaces_and_odd_bytes() {
        let text = b"/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/me/USB\\040STICK vfat rw 0 0\nbad\n";
        let points: Vec<PathBuf> = parse(text).into_iter().map(|mount| mount.point).collect();
        assert_eq!(points, [PathBuf::from("/"), PathBuf::from("/media/me/USB STICK")]);
        assert_eq!(unescape_octal(b"a\\134b\\9"), b"a\\b\\9");
    }

    #[test]
    fn a_path_is_on_the_device_of_its_deepest_and_latest_mount() {
        let table = b"/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/my\\040disk vfat rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n\
            /dev/sdc1 /media/my\\040disk vfat rw 0 0\n";
        let device = |path: &str| device_in(parse(table), Path::new(path));
        assert_eq!(device("/media/my disk/a.txt"), Some("/dev/sdc1".into()));
        assert_eq!(device("/media/my diskette"), Some("/dev/sda1".into()));
        assert_eq!(device("/tmp/x"), None);
    }
}
