//! Where trashed items live: the home trash and the per-volume trash cans of the freedesktop trash spec
//! (`$topdir/.Trash/$uid` and `$topdir/.Trash-$uid`), which hold what was trashed on a USB stick or another partition.

use std::{
    ffi::OsString,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

const FILES: &str = "files";
const INFO: &str = "info";
const SHARED_TRASH: &str = ".Trash";
const OWN_TRASH_PREFIX: &str = ".Trash-";
/// The sticky bit the spec requires on a shared `$topdir/.Trash`; without it the folder is not trusted.
const STICKY: u32 = 0o1000;

/// A trash can: `files/` with the items and `info/` with a `.trashinfo` sidecar per item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashCan {
    pub root: PathBuf,
    /// The volume a per-volume can belongs to; `Path=` lines there are relative to it. `None` for the home trash.
    pub topdir: Option<PathBuf>,
}

impl TrashCan {
    pub fn files(&self) -> PathBuf {
        self.root.join(FILES)
    }

    pub fn info(&self) -> PathBuf {
        self.root.join(INFO)
    }

    /// The can holding a top-level trashed item, from the shape of its path alone (`<can>/files/<name>`).
    pub fn of_item(trashed: &Path) -> Option<Self> {
        let files = trashed.parent()?;
        if files.file_name()? != FILES {
            return None;
        }
        let root = files.parent()?;
        if Some(root) == home_root().as_deref() {
            return Some(Self {
                root: root.to_path_buf(),
                topdir: None,
            });
        }
        let uid = uid();
        let name = root.file_name()?.as_bytes();
        let topdir = if name.strip_prefix(OWN_TRASH_PREFIX.as_bytes()) == Some(uid.as_bytes()) {
            root.parent()?
        } else if name == uid.as_bytes() && root.parent()?.file_name()? == SHARED_TRASH {
            root.parent()?.parent()?
        } else {
            return None;
        };
        Some(Self {
            root: root.to_path_buf(),
            topdir: Some(topdir.to_path_buf()),
        })
    }

    /// Turns a decoded `Path=` value into an absolute path.
    pub fn resolve(&self, path: PathBuf) -> PathBuf {
        match &self.topdir {
            Some(top) if path.is_relative() => top.join(path),
            _ => path,
        }
    }
}

pub fn home() -> Option<TrashCan> {
    Some(TrashCan {
        root: home_root()?,
        topdir: None,
    })
}

fn home_root() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("Trash"))
}

/// Every trash can of this user that exists now: the home one first, then those of the mounted volumes.
pub fn all() -> Vec<TrashCan> {
    let mounts = crate::mounts::mounts();
    let mut cans: Vec<TrashCan> = home().into_iter().collect();
    for can in mounts.iter().flat_map(|mount| volume_cans(&mount.point)) {
        if !cans.contains(&can) {
            cans.push(can);
        }
    }
    cans
}

/// The cans of one volume whose `files/` exists; a shared `.Trash` counts only if it is a real folder with the
/// sticky bit, as the spec asks (otherwise another user could plant it).
pub fn volume_cans(topdir: &Path) -> Vec<TrashCan> {
    let uid = uid();
    let shared = topdir.join(SHARED_TRASH);
    let shared_ok = std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && m.mode() & STICKY != 0);
    let mut own = OsString::from(OWN_TRASH_PREFIX);
    own.push(&uid);
    let candidates = [shared_ok.then(|| shared.join(&uid)), Some(topdir.join(own))];
    candidates
        .into_iter()
        .flatten()
        .filter(|root| std::fs::symlink_metadata(root.join(FILES)).is_ok_and(|m| m.is_dir()))
        .map(|root| TrashCan {
            root,
            topdir: Some(topdir.to_path_buf()),
        })
        .collect()
}

fn uid() -> OsString {
    // SAFETY: getuid has no preconditions and cannot fail.
    OsString::from(unsafe { libc::getuid() }.to_string())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::test_support::scratch_dir;

    #[test]
    fn volume_cans_need_a_files_folder_and_a_sticky_shared_trash() {
        let top = scratch_dir("trash_cans");
        let uid = uid();
        let mut own = OsString::from(OWN_TRASH_PREFIX);
        own.push(&uid);
        assert!(volume_cans(&top).is_empty());

        std::fs::create_dir_all(top.join(&own).join(FILES)).unwrap();
        std::fs::create_dir_all(top.join(SHARED_TRASH).join(&uid).join(FILES)).unwrap();
        let roots = |top: &Path| volume_cans(top).into_iter().map(|c| c.root).collect::<Vec<_>>();
        assert_eq!(
            roots(&top),
            [top.join(&own)],
            "a shared .Trash without the sticky bit is ignored"
        );

        std::fs::set_permissions(top.join(SHARED_TRASH), std::fs::Permissions::from_mode(0o1777)).unwrap();
        assert_eq!(roots(&top), [top.join(SHARED_TRASH).join(&uid), top.join(&own)]);

        let item = top.join(SHARED_TRASH).join(&uid).join(FILES).join("x");
        let can = TrashCan::of_item(&item).unwrap();
        assert_eq!(can.topdir.as_deref(), Some(top.as_path()));
        assert_eq!(can.resolve(PathBuf::from("docs/x")), top.join("docs/x"));
        assert_eq!(can.resolve(PathBuf::from("/abs/x")), Path::new("/abs/x"));
        assert_eq!(
            TrashCan::of_item(&top.join(&own).join(FILES).join("y")).unwrap().root,
            top.join(&own)
        );
        assert!(TrashCan::of_item(&top.join("files").join("z")).is_none());
    }
}
