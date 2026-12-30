//! Tab completion of a folder path typed in the location bar.

use std::path::Path;

const SEPARATOR: char = '/';
const HOME: &str = "~";

/// What the location text becomes and which folders it could still mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathCompletion {
    /// The text extended as far as all candidates agree, with a `/` after a single match.
    pub text: String,
    /// Names of the matching folders, sorted.
    pub candidates: Vec<String>,
}

/// Completes the last component of `text` to the subfolders of its parent; a leading `~` stands for `home`. Hidden
/// folders are offered when `show_hidden` is on or the typed part starts with a dot. A case-sensitive match is
/// preferred, then a case-insensitive one. `None` when nothing matches.
pub fn complete_path(text: &str, home: Option<&Path>, show_hidden: bool) -> Option<PathCompletion> {
    let expanded = match (text.strip_prefix(HOME), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(SEPARATOR) => {
            format!("{}{rest}", home.display())
        }
        _ => text.to_owned(),
    };
    let (dir, typed) = expanded.split_at(expanded.rfind(SEPARATOR)? + 1);
    let dir_text = dir.to_owned();
    let folders = subfolders(Path::new(&dir_text), show_hidden || typed.starts_with('.'));
    let exact: Vec<&String> = folders.iter().filter(|name| name.starts_with(typed)).collect();
    let typed_lower = typed.to_lowercase();
    let matches = if exact.is_empty() {
        folders
            .iter()
            .filter(|name| name.to_lowercase().starts_with(&typed_lower))
            .collect()
    } else {
        exact
    };
    let first = matches.first()?;
    let common = common_prefix(first, matches.iter().skip(1).map(|s| s.as_str()));
    let mut completed = format!("{dir_text}{common}");
    if matches.len() == 1 {
        completed.push(SEPARATOR);
    }
    Some(PathCompletion {
        text: completed,
        candidates: matches.into_iter().cloned().collect(),
    })
}

fn subfolders(dir: &Path, hidden: bool) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter(|entry| is_dir_following_links(&entry.path()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| hidden || !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

fn is_dir_following_links(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir())
}

/// The longest start `first` shares with all `others`, ignoring case, in the letters of `first`.
fn common_prefix<'a>(first: &'a str, others: impl Iterator<Item = &'a str>) -> &'a str {
    let mut end = first.len();
    for other in others {
        let shared: usize = first
            .char_indices()
            .zip(other.chars())
            .take_while(|((_, a), b)| a.to_lowercase().eq(b.to_lowercase()))
            .map(|((i, a), _)| i + a.len_utf8())
            .last()
            .unwrap_or(0);
        end = end.min(shared);
    }
    first.get(..end).unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> std::path::PathBuf {
        let root = crate::test_support::scratch_dir("complete");
        for dir in ["Documents", "Downloads", "Desktop", "music", ".config", "Music"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("Doc.txt"), b"not a folder").unwrap();
        root
    }

    fn complete(root: &Path, typed: &str) -> Option<PathCompletion> {
        complete_path(&format!("{}/{typed}", root.display()), None, false)
    }

    #[test]
    fn a_single_match_is_completed_with_a_slash() {
        let root = tree();
        let done = complete(&root, "Doc").unwrap();
        assert_eq!(done.text, format!("{}/Documents/", root.display()));
        assert_eq!(done.candidates, ["Documents"]);
    }

    #[test]
    fn several_matches_extend_to_their_common_start() {
        let root = tree();
        let done = complete(&root, "D").unwrap();
        assert_eq!(done.text, format!("{}/D", root.display()));
        assert_eq!(done.candidates, ["Desktop", "Documents", "Downloads"]);
        let done = complete(&root, "Do").unwrap();
        assert_eq!(done.text, format!("{}/Do", root.display()));
        assert_eq!(
            complete(&root, "Dow").unwrap().text,
            format!("{}/Downloads/", root.display())
        );
    }

    #[test]
    fn case_sensitive_matches_win_then_any_case() {
        let root = tree();
        assert_eq!(complete(&root, "m").unwrap().candidates, ["music"]);
        assert_eq!(complete(&root, "des").unwrap().candidates, ["Desktop"]);
        assert_eq!(
            complete(&root, "des").unwrap().text,
            format!("{}/Desktop/", root.display())
        );
    }

    #[test]
    fn hidden_folders_only_when_asked_for() {
        let root = tree();
        assert_eq!(complete(&root, "").unwrap().candidates.len(), 5);
        assert_eq!(complete(&root, ".c").unwrap().candidates, [".config"]);
        let all = complete_path(&format!("{}/", root.display()), None, true).unwrap();
        assert_eq!(all.candidates.len(), 6);
    }

    #[test]
    fn nothing_matching_and_a_tilde_for_home() {
        let root = tree();
        assert_eq!(complete(&root, "zzz"), None);
        assert_eq!(complete_path("relative", None, false), None);
        let done = complete_path("~/Dow", Some(&root), false).unwrap();
        assert_eq!(done.text, format!("{}/Downloads/", root.display()));
    }
}
