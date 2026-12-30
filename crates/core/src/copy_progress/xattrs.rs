//! Extended attributes travel with a copy, as `cp -a` and GIO (Nautilus, Nemo) do: the download origin
//! (`user.xdg.origin.url`), tags, comments, POSIX ACLs (`system.posix_acl_*`) and the like.

use std::fs::File;

/// Best effort: a name the destination file system or the process may not set (`security.*`, `trusted.*`,
/// ENOTSUP on FAT) is left out and the rest still copied. Call it before the mode is applied, since `user.*`
/// attributes need write access to the inode.
pub(super) fn copy(from: &File, to: &File) {
    #[cfg(target_os = "linux")]
    linux::copy(from, to);
    #[cfg(not(target_os = "linux"))]
    let _ = (from, to);
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{ffi::CStr, fs::File, os::fd::AsRawFd};

    use tracing::debug;

    /// A list or value that keeps changing size between the size query and the read is given up after this.
    const SIZE_RETRIES: usize = 4;

    pub(super) fn copy(from: &File, to: &File) {
        let Some(names) = names(from) else {
            return;
        };
        for name in names.split(|&b| b == 0).filter(|n| !n.is_empty()) {
            let Ok(name) = CStr::from_bytes_with_nul(&[name, &[0]].concat()).map(CStr::to_owned) else {
                continue;
            };
            let Some(value) = value(from, &name) else {
                continue;
            };
            // SAFETY: valid fd, NUL-terminated name, value pointer and length from one live Vec.
            let set = unsafe { libc::fsetxattr(to.as_raw_fd(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) };
            if set != 0 {
                debug!(?name, err = %std::io::Error::last_os_error(), "extended attribute not copied");
            }
        }
    }

    fn names(file: &File) -> Option<Vec<u8>> {
        // SAFETY: valid fd; the callback gets a buffer pointer and its exact length.
        read_sized(|buf, len| unsafe { libc::flistxattr(file.as_raw_fd(), buf.cast(), len) })
    }

    fn value(file: &File, name: &CStr) -> Option<Vec<u8>> {
        // SAFETY: valid fd, NUL-terminated name; the callback gets a buffer pointer and its exact length.
        read_sized(|buf, len| unsafe { libc::fgetxattr(file.as_raw_fd(), name.as_ptr(), buf.cast(), len) })
    }

    /// The xattr calls answer their size for a zero length and ERANGE when it grew since.
    fn read_sized(mut call: impl FnMut(*mut u8, usize) -> isize) -> Option<Vec<u8>> {
        for _ in 0..SIZE_RETRIES {
            let size = usize::try_from(call(std::ptr::null_mut(), 0)).ok()?;
            if size == 0 {
                return Some(Vec::new());
            }
            let mut buf = vec![0_u8; size];
            match usize::try_from(call(buf.as_mut_ptr(), buf.len())) {
                Ok(n) => {
                    buf.truncate(n);
                    return Some(buf);
                }
                Err(_) if std::io::Error::last_os_error().raw_os_error() == Some(libc::ERANGE) => {}
                Err(_) => return None,
            }
        }
        None
    }
}
