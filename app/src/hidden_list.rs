//! Names a folder hides besides dot files, like Nautilus, Nemo and cosmic-files: those listed one per line in the
//! folder's `.hidden` file, and backup files ending in `~` (GIO's "is backup").

use std::{collections::HashSet, ffi::OsString, os::unix::ffi::OsStringExt, path::Path};

use mykrut_core::FileEntry;

const HIDDEN_FILE: &str = ".hidden";
pub const BACKUP_SUFFIX: char = '~';
/// A `.hidden` file bigger than this is not read (it is a list of names, never this long).
const MAX_HIDDEN_FILE: u64 = 1024 * 1024;

/// The names of `dir`'s `.hidden` file; empty when there is none.
#[derive(Debug, Default)]
pub struct HiddenNames(HashSet<OsString>);

impl HiddenNames {
    /// Reads `dir/.hidden`; runs off the UI thread with the listing.
    pub fn read(dir: &Path) -> Self {
        let path = dir.join(HIDDEN_FILE);
        if std::fs::metadata(&path).map_or(true, |m| !m.is_file() || m.len() > MAX_HIDDEN_FILE) {
            return Self::default();
        }
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        Self(
            bytes
                .split(|&b| b == b'\n')
                .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
                .filter(|line| !line.is_empty())
                .map(|line| OsString::from_vec(line.to_vec()))
                .collect(),
        )
    }

    /// Marks the listed names and backup files hidden.
    pub fn mark(&self, entries: &mut [FileEntry]) {
        for entry in entries.iter_mut().filter(|e| !e.is_hidden) {
            entry.is_hidden = entry.name().ends_with(BACKUP_SUFFIX)
                || entry.path.file_name().is_some_and(|name| self.0.contains(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_names_and_backups_are_hidden_and_others_stay() {
        let dir = crate::tests::fixture("hidden-list");
        std::fs::write(dir.join(".hidden"), "sub\r\nnot-there\n\n").unwrap();
        std::fs::write(dir.join("notes.txt~"), "").unwrap();
        let mut entries = mykrut_core::LocalFs::list_sync(&dir).unwrap();
        HiddenNames::read(&dir).mark(&mut entries);
        let hidden = |name: &str| entries.iter().find(|e| e.name() == name).unwrap().is_hidden;
        assert!(hidden("sub"));
        assert!(hidden("notes.txt~"));
        assert!(hidden(".hidden"));
        assert!(!hidden("a.txt"));
        assert!(HiddenNames::read(&dir.join("sub")).0.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
