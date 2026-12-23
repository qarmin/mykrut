//! The `Locations`, `Files` and `UriScheme` keys of an action: which folders and items it is meant for.

use std::path::Path;

use super::split_list;
use crate::pattern::NamePattern;

const FORBID: char = '!';
const FILE_SCHEME: &str = "file";
/// The folder gvfs shows its mounts in, below the user's runtime folder; each is named `sftp:host=...`.
const GVFS_DIR: &str = "gvfs";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    pattern: NamePattern,
    /// Compared with the whole path instead of the name.
    whole: bool,
}

impl Rule {
    /// `/abs/*`, `~/abs` and `*x` are compared with the full path, `a/b` with its end, the rest with the name.
    fn parse(text: &str, home: Option<&Path>) -> Option<Self> {
        let expanded = match text.strip_prefix('~') {
            Some(rest) => format!("{}{rest}", home?.display()),
            None => text.to_owned(),
        };
        let whole = expanded.starts_with(['/', '*']);
        let inside = !whole && expanded.contains('/');
        let glob = if inside { format!("*/{expanded}") } else { expanded };
        Some(Self {
            pattern: NamePattern::parse(&glob)?,
            whole: whole || inside,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        if self.whole {
            return self.pattern.matches(&path.to_string_lossy());
        }
        path.file_name()
            .is_some_and(|name| self.pattern.matches(&name.to_string_lossy()))
    }
}

/// A path has to match one of the allowed patterns (when there are any) and none of the forbidden ones (`!`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PathRules {
    allowed: Vec<Rule>,
    forbidden: Vec<Rule>,
}

impl PathRules {
    pub fn parse(list: &str, home: Option<&Path>) -> Self {
        let mut rules = Self::default();
        for entry in split_list(list) {
            let (side, text) = match entry.strip_prefix(FORBID) {
                Some(text) => (&mut rules.forbidden, text),
                None => (&mut rules.allowed, entry),
            };
            side.extend(Rule::parse(text, home));
        }
        rules
    }

    pub fn allow(&self, path: &Path) -> bool {
        (self.allowed.is_empty() || self.allowed.iter().any(|rule| rule.matches(path)))
            && !self.forbidden.iter().any(|rule| rule.matches(path))
    }
}

/// The URI scheme a folder is reached with: that of the gvfs mount it is in, else `file`.
pub(super) fn scheme_of(folder: &Path) -> String {
    let mut parts = folder.components().map(|part| part.as_os_str().to_string_lossy());
    parts
        .by_ref()
        .find(|part| part == GVFS_DIR)
        .and_then(|_| Some(parts.next()?.split_once(':')?.0.to_owned()))
        .map_or_else(
            || FILE_SCHEME.to_owned(),
            |mount| match mount.strip_suffix("-share") {
                Some(scheme) => scheme.to_owned(),
                None => mount,
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allow(list: &str, path: &str) -> bool {
        PathRules::parse(list, Some(Path::new("/home/u"))).allow(Path::new(path))
    }

    #[test]
    fn patterns_look_at_the_name_or_the_whole_path_and_forbidden_ones_win() {
        assert!(allow(".*;!.config;", "/home/u/.cache") && !allow(".*;!.config;", "/home/u/.config"));
        assert!(!allow(".*", "/home/u/.cache/thumbs"), "only the name counts");
        assert!(allow("~/Music", "/home/u/Music") && !allow("~/Music", "/mnt/Music"));
        assert!(allow("/mnt/*", "/mnt/disk/a") && !allow("/mnt/*", "/media/mnt/a"));
        assert!(allow("*/src/*", "/home/u/src/lib") && allow("src/lib", "/home/u/src/lib"));
        assert!(allow("!*.bak;", "/a/x.txt") && !allow("!*.bak;", "/a/x.bak"));
        assert!(allow("", "/a"));
    }

    #[test]
    fn a_folder_of_a_gvfs_mount_has_the_scheme_of_the_mount() {
        let scheme = |path: &str| scheme_of(Path::new(path));
        assert_eq!(scheme("/run/user/1000/gvfs/sftp:host=nas,user=joe/home"), "sftp");
        assert_eq!(scheme("/run/user/1000/gvfs/smb-share:server=nas,share=pub"), "smb");
        assert_eq!(scheme("/run/user/1000/gvfs"), "file");
        assert_eq!(scheme("/home/u"), "file");
    }
}
