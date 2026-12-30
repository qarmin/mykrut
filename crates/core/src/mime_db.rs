//! File types by name from the shared-mime-info database (`mime/globs2` under the XDG data directories), the names
//! Nautilus, Nemo, `mimeapps.list` and icon themes use; `mime_guess` gives other names for some types
//! (`application/x-sh` for `application/x-shellscript`, `text/x-toml` for `application/toml`) and is only asked when
//! the database is missing or does not know the name.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::OnceLock,
};

/// The globs of one database: `*.ext` patterns and whole file names, lower case, the heaviest type per pattern.
#[derive(Default)]
pub(crate) struct Globs {
    extensions: HashMap<String, (u32, &'static str)>,
    names: HashMap<String, (u32, &'static str)>,
}

static GLOBS: OnceLock<Globs> = OnceLock::new();

/// The type of a file called `name`, from the system's database.
pub fn mime_by_name(name: &str) -> Option<&'static str> {
    GLOBS.get_or_init(load).lookup(name)
}

fn load() -> Globs {
    let mut globs = Globs::default();
    let mut interned = HashSet::new();
    // the first directory wins, as in the XDG lookup order
    for dir in data_dirs().iter().rev() {
        if let Ok(text) = std::fs::read_to_string(dir.join("mime/globs2")) {
            globs.add(&text, &mut interned);
        }
    }
    globs
}

/// The XDG data directories, that of the user first.
pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    home.into_iter()
        .chain(system.split(':').filter(|dir| !dir.is_empty()).map(PathBuf::from))
        .collect()
}

impl Globs {
    /// Adds the lines `weight:type:pattern[:flags]` of a `globs2`; a later file replaces an earlier one's patterns.
    pub(crate) fn add(&mut self, text: &str, interned: &mut HashSet<&'static str>) {
        let mut seen = HashSet::new();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split(':');
            let (Some(weight), Some(mime), Some(pattern)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            let Ok(weight) = weight.parse::<u32>() else {
                continue;
            };
            let mime = intern(mime, interned);
            let pattern = pattern.to_lowercase();
            let (map, key) = match pattern.strip_prefix("*.") {
                Some(ext) if !has_wildcard(ext) => (&mut self.extensions, ext.to_owned()),
                _ if !has_wildcard(&pattern) => (&mut self.names, pattern),
                _ => continue,
            };
            let fresh = seen.insert(key.clone());
            match map.get(&key) {
                Some(&(kept, _)) if !fresh && kept >= weight => {}
                _ => {
                    map.insert(key, (weight, mime));
                }
            }
        }
    }

    pub(crate) fn lookup(&self, name: &str) -> Option<&'static str> {
        let lower = name.to_lowercase();
        if let Some(&(_, mime)) = self.names.get(&lower) {
            return Some(mime);
        }
        // the longest extension first: `a.tar.gz` is a compressed tar, not just gzip
        lower
            .match_indices('.')
            .filter_map(|(at, _)| self.extensions.get(lower.get(at + 1..)?))
            .map(|&(_, mime)| mime)
            .next()
    }
}

fn has_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

fn intern(mime: &str, interned: &mut HashSet<&'static str>) -> &'static str {
    if let Some(&kept) = interned.get(mime) {
        return kept;
    }
    // once per type of the database (about a thousand), alive for the whole run like mime_guess's tables
    let kept: &'static str = Box::leak(mime.to_owned().into_boxed_str());
    interned.insert(kept);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# comment\n\
        50:application/x-shellscript:*.sh\n\
        50:application/gzip:*.gz\n\
        50:application/x-compressed-tar:*.tar.gz\n\
        55:image/jpeg:*.JPG\n\
        50:text/x-makefile:makefile\n\
        60:application/x-sharedlib:*.so.[0-9]*\n\
        40:text/plain:*.sh\n";

    fn sample() -> Globs {
        let mut globs = Globs::default();
        globs.add(SAMPLE, &mut HashSet::new());
        globs
    }

    #[test]
    fn extensions_names_and_the_longest_extension_win() {
        let globs = sample();
        assert_eq!(globs.lookup("run.sh"), Some("application/x-shellscript"));
        assert_eq!(globs.lookup("PHOTO.jpg"), Some("image/jpeg"));
        assert_eq!(globs.lookup("backup.tar.gz"), Some("application/x-compressed-tar"));
        assert_eq!(globs.lookup("notes.gz"), Some("application/gzip"));
        assert_eq!(globs.lookup("Makefile"), Some("text/x-makefile"));
        assert_eq!(
            globs.lookup("libfoo.so.1"),
            None,
            "wildcard patterns are left to mime_guess"
        );
        assert_eq!(globs.lookup("README"), None);
    }

    #[test]
    fn a_later_database_replaces_the_patterns_of_an_earlier_one() {
        let mut globs = sample();
        globs.add("10:text/x-mine:*.sh\n", &mut HashSet::new());
        assert_eq!(globs.lookup("a.sh"), Some("text/x-mine"));
    }
}
