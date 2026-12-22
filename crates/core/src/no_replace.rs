//! Rename that never replaces an existing destination, without a window between checking and renaming.

use std::{ffi::CString, io, os::unix::ffi::OsStrExt, path::Path};

/// Renames `from` to `to`, failing with [`io::ErrorKind::AlreadyExists`] when anything (even a dangling symlink) is
/// at `to`. Uses `renameat2(RENAME_NOREPLACE)`, which is atomic; on a file system without it (some FUSE or network
/// mounts answer `EINVAL`) it falls back to checking first and then renaming.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let from_c = c_path(from)?;
    let to_c = c_path(to)?;
    // SAFETY: both pointers are NUL-terminated strings alive for the call; AT_FDCWD resolves relative paths as std does.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from_c.as_ptr(),
            libc::AT_FDCWD,
            to_c.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            std::fs::rename(from, to)
        }
        _ => Err(err),
    }
}

pub(crate) fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::scratch_dir;

    #[test]
    fn moves_onto_a_free_name() {
        let dir = scratch_dir("no_replace_free");
        std::fs::write(dir.join("a"), b"a").unwrap();
        rename_no_replace(&dir.join("a"), &dir.join("b")).unwrap();
        assert_eq!(std::fs::read(dir.join("b")).unwrap(), b"a");
        assert!(!dir.join("a").exists());
    }

    #[test]
    fn refuses_an_occupied_name_even_a_dangling_symlink() {
        let dir = scratch_dir("no_replace_taken");
        std::fs::write(dir.join("a"), b"a").unwrap();
        std::fs::write(dir.join("b"), b"b").unwrap();
        std::os::unix::fs::symlink(dir.join("missing"), dir.join("link")).unwrap();
        for taken in ["b", "link"] {
            let err = rename_no_replace(&dir.join("a"), &dir.join(taken)).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(std::fs::read(dir.join("b")).unwrap(), b"b");
        assert_eq!(std::fs::read(dir.join("a")).unwrap(), b"a");
    }
}
