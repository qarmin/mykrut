//! "Apply to enclosed items" of the Permissions tab: a folder's new permission bits go down its whole tree.

use std::path::{Path, PathBuf};

use crate::i18n::{trf, trn};

/// The execute bits of owner, group and others.
const EXECUTE_BITS: u32 = 0o111;

#[derive(Debug, Default)]
pub struct Outcome {
    pub changed: usize,
    /// The first item that could not be changed or read, with why; `failed` counts all of them.
    pub first_failure: Option<(PathBuf, String)>,
    pub failed: usize,
}

impl Outcome {
    pub(crate) fn fail(&mut self, path: PathBuf, why: String) {
        self.failed += 1;
        self.first_failure.get_or_insert((path, why));
    }

    pub fn message(&self) -> Result<String, String> {
        let items = |n: usize| trn(n as u64, "{n} item", "{n} items", &[]);
        let changed = items(self.changed);
        match &self.first_failure {
            None => Ok(trf("Permissions set on {items}", &[("items", &changed)])),
            Some((path, why)) => Err(trf(
                "Permissions set on {items}, {failed} could not be changed ({path}: {why})",
                &[
                    ("items", &changed),
                    ("failed", &items(self.failed)),
                    ("path", &path.display().to_string()),
                    ("why", why),
                ],
            )),
        }
    }
}

/// What a file below the folder gets: read and write from `mode`, its own execute bits, so documents do not become
/// executable and programs stay runnable (like `chmod -R a=rwX` keeps files without execute).
pub fn file_mode(mode: u32, current: u32) -> u32 {
    (mode & !EXECUTE_BITS) | (current & EXECUTE_BITS)
}

/// `mode` on `root` and every folder below it, [`file_mode`] on the files; symbolic links are left alone and other
/// file systems mounted inside are not entered. Folders are changed before their content is read.
pub fn apply(root: &Path, mode: u32) -> Outcome {
    let mut outcome = Outcome::default();
    for item in walkdir::WalkDir::new(root).follow_links(false).same_file_system(true) {
        let item = match item {
            Ok(item) => item,
            Err(e) => {
                let path = e.path().map_or_else(|| root.to_path_buf(), Path::to_path_buf);
                outcome.fail(path, crate::errors::file_op(&e.into()));
                continue;
            }
        };
        let kind = item.file_type();
        if kind.is_symlink() {
            continue;
        }
        let wanted = if kind.is_dir() {
            mode
        } else {
            match std::fs::symlink_metadata(item.path()) {
                Ok(meta) => file_mode(mode, std::os::unix::fs::MetadataExt::mode(&meta)),
                Err(e) => {
                    outcome.fail(item.path().to_path_buf(), crate::errors::io(&e));
                    continue;
                }
            }
        };
        match mykrut_core::set_permissions(item.path(), wanted) {
            Ok(()) => outcome.changed += 1,
            Err(e) => outcome.fail(item.path().to_path_buf(), crate::errors::file_op(&e)),
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    fn mode_of(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn files_keep_their_execute_bits_and_folders_take_the_mode() {
        let root = crate::tests::test_root().join(format!("mykrut-chmod-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("doc.txt"), b"x").unwrap();
        fs::write(root.join("sub/run.sh"), b"x").unwrap();
        fs::set_permissions(root.join("sub/run.sh"), fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", root.join("link")).unwrap();

        let outcome = apply(&root, 0o750);
        assert_eq!(outcome.failed, 0, "{outcome:?}");
        assert_eq!(outcome.changed, 4);
        assert_eq!(mode_of(&root), 0o750);
        assert_eq!(mode_of(&root.join("sub")), 0o750);
        assert_eq!(mode_of(&root.join("doc.txt")), 0o640);
        assert_eq!(mode_of(&root.join("sub/run.sh")), 0o740);
        assert_eq!(outcome.message(), Ok("Permissions set on 4 items".to_owned()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_file_mode_mixes_the_chosen_read_write_with_its_own_execute() {
        assert_eq!(file_mode(0o755, 0o644), 0o644);
        assert_eq!(file_mode(0o700, 0o755), 0o711);
    }
}
