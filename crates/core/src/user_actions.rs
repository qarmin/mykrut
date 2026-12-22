//! Menu entries defined by files in Nemo's `.nemo_action` format, so actions written for Nemo show up in mykrut
//! unchanged: `Name`, `Exec`, `Selection`, `Extensions`, `Mimetypes`, `Separator`, `Quote`, `Dependencies`,
//! `Active`, `Conditions` (only `exec` and `dir_exists`, see `conditions`).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::scripts::file_uri;

pub const ACTION_EXTENSION: &str = "nemo_action";
const SECTION: &str = "Nemo Action";
const LIST_SEPARATOR: char = ';';
/// Extension words with a meaning of their own in `Extensions`.
const EXT_ANY: &str = "any";
const EXT_DIR: &str = "dir";
const EXT_NO_DIRS: &str = "nodirs";
const EXT_NONE: &str = "none";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionRule {
    Single,
    Multiple,
    Any,
    /// The background of a folder, nothing selected.
    None,
    NotNone,
    Exactly(usize),
}

impl SelectionRule {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        Some(match text.as_str() {
            "s" | "single" => Self::Single,
            "m" | "multiple" => Self::Multiple,
            "any" => Self::Any,
            "none" => Self::None,
            "notnone" => Self::NotNone,
            other => Self::Exactly(other.parse().ok()?),
        })
    }

    fn accepts(self, count: usize) -> bool {
        match self {
            Self::Single => count == 1,
            Self::Multiple => count > 1,
            Self::Any => true,
            Self::None => count == 0,
            Self::NotNone => count > 0,
            Self::Exactly(n) => count == n,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quote {
    None,
    Single,
    Double,
    Backtick,
}

impl Quote {
    fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "single" => Self::Single,
            "double" => Self::Double,
            "backtick" => Self::Backtick,
            _ => Self::None,
        }
    }

    fn wrap(self, text: &str) -> String {
        match self {
            Self::None => text.to_owned(),
            Self::Single => format!("'{text}'"),
            Self::Double => format!("\"{text}\""),
            Self::Backtick => format!("`{text}`"),
        }
    }
}

/// One selected item as the conditions of an action see it.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub path: &'a Path,
    pub is_dir: bool,
    pub mime: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserAction {
    /// The `.nemo_action` file; `<file>` in `Exec` is relative to its folder.
    pub file: PathBuf,
    name: String,
    exec: String,
    selection: SelectionRule,
    extensions: Vec<String>,
    mimetypes: Vec<String>,
    separator: String,
    quote: Quote,
}

impl UserAction {
    /// The action of one file, or `None` when it is inactive, malformed, needs a missing program or has a condition
    /// that fails or that mykrut does not check.
    pub fn parse(file: &Path, text: &str) -> Option<Self> {
        let keys = section(text, SECTION)?;
        let get = |key: &str| keys.get(key).map(String::as_str);
        let beside = file.parent().unwrap_or_else(|| Path::new("/"));
        if get("Active").is_some_and(|v| v.eq_ignore_ascii_case("false"))
            || get("Conditions").is_some_and(|list| !conditions::hold(list, beside))
        {
            return None;
        }
        let list = |key: &str| -> Vec<String> {
            get(key).map_or_default(|v| {
                v.split(LIST_SEPARATOR)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
        };
        if !list("Dependencies").iter().all(|program| on_path(program)) {
            return None;
        }
        let extensions: Vec<String> = list("Extensions").iter().map(|e| e.to_ascii_lowercase()).collect();
        let mimetypes = list("Mimetypes");
        if extensions.is_empty() && mimetypes.is_empty() {
            return None;
        }
        Some(Self {
            file: file.to_path_buf(),
            name: get("Name")?.to_owned(),
            exec: get("Exec")?.to_owned(),
            selection: SelectionRule::parse(get("Selection")?)?,
            extensions,
            mimetypes,
            separator: get("Separator").map_or_else(|| " ".to_owned(), str::to_owned),
            quote: get("Quote").map_or(Quote::None, Quote::parse),
        })
    }

    /// The label with `%N` (the name of the first item) filled in.
    pub fn label(&self, selected: &[Target]) -> String {
        let first = selected.first().map_or_else(String::new, |t| file_name(t.path));
        self.name.replace("%N", &first).replace("%f", &first)
    }

    /// Whether the action is offered for this selection: its count fits `Selection` and every item fits
    /// `Extensions` or `Mimetypes`.
    pub fn applies(&self, selected: &[Target]) -> bool {
        self.selection.accepts(selected.len()) && selected.iter().all(|t| self.fits(t))
    }

    fn fits(&self, target: &Target) -> bool {
        let ext = target
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        let by_extension = self.extensions.iter().any(|rule| match rule.as_str() {
            EXT_ANY => true,
            EXT_DIR => target.is_dir,
            EXT_NO_DIRS => !target.is_dir,
            EXT_NONE => !target.is_dir && ext.is_none(),
            wanted => !target.is_dir && ext.as_deref() == Some(wanted),
        });
        by_extension
            || target
                .mime
                .is_some_and(|mime| self.mimetypes.iter().any(|p| mime_matches(p, mime)))
    }

    /// The command line of `Exec` with its tokens filled in, as arguments (no shell): `%F` paths, `%U` URIs, `%P`
    /// the current folder, `%N`/`%f` the first name, `%p` the folder's name, `%%` a percent sign; `<file>` names a
    /// file beside the action.
    pub fn command(&self, selected: &[PathBuf], current: &Path) -> Option<Command> {
        let joined = |items: Vec<String>| {
            items
                .iter()
                .map(|s| self.quote.wrap(s))
                .collect::<Vec<_>>()
                .join(&self.separator)
        };
        let paths = joined(selected.iter().map(|p| p.display().to_string()).collect());
        let uris = joined(selected.iter().map(|p| file_uri(p)).collect());
        let first = selected.first().map_or_else(String::new, |p| file_name(p));
        let beside = self.file.parent().unwrap_or_else(|| Path::new("/"));
        let mut args = Vec::new();
        for word in split_words(&self.exec) {
            let word = expand_beside(&word, beside);
            // A list token that is a word of its own becomes one argument per item, the way a shell would split it.
            match word.as_str() {
                "%F" if self.separator == " " && self.quote == Quote::None => {
                    args.extend(selected.iter().map(|p| p.display().to_string()));
                }
                "%U" if self.separator == " " && self.quote == Quote::None => {
                    args.extend(selected.iter().map(|p| file_uri(p)));
                }
                _ => args.push(expand(&word, &paths, &uris, current, &first)),
            }
        }
        let (program, rest) = args.split_first()?;
        let mut command = Command::new(program);
        command
            .args(rest)
            .current_dir(current)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(command)
    }
}

/// Every valid action in `dirs` (the first folder wins for a file name), sorted by label.
pub fn load(dirs: &[PathBuf]) -> Vec<UserAction> {
    let mut by_name: HashMap<std::ffi::OsString, UserAction> = HashMap::new();
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        for path in read.flatten().map(|e| e.path()) {
            let Some(name) = path.file_name().map(std::ffi::OsStr::to_os_string) else {
                continue;
            };
            if path.extension().is_none_or(|e| e != ACTION_EXTENSION) || by_name.contains_key(&name) {
                continue;
            }
            if let Some(action) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| UserAction::parse(&path, &text))
            {
                by_name.insert(name, action);
            }
        }
    }
    let mut actions: Vec<UserAction> = by_name.into_values().collect();
    actions.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.file.cmp(&b.file)));
    actions
}

/// Where actions are looked for: mykrut's own folder, then Nemo's in the user and system data folders.
pub fn action_dirs(user_data: Option<&Path>, own_subdir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data) = user_data {
        dirs.push(data.join(own_subdir));
        dirs.push(data.join("nemo/actions"));
    }
    dirs.extend(
        crate::icon_theme::data_dirs()
            .into_iter()
            .map(|d| d.join("nemo/actions")),
    );
    dirs
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn mime_matches(pattern: &str, mime: &str) -> bool {
    match pattern.strip_suffix("/*") {
        Some(major) => mime.split_once('/').is_some_and(|(m, _)| m == major),
        None => pattern == mime,
    }
}

fn on_path(program: &str) -> bool {
    let program = program.trim_start_matches('!');
    if program.contains('/') {
        return Path::new(program).exists();
    }
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// `<script.sh>` becomes the path of `script.sh` beside the action file.
fn expand_beside(word: &str, beside: &Path) -> String {
    match word.strip_prefix('<').and_then(|w| w.strip_suffix('>')) {
        Some(inner) => {
            let mut parts = inner.splitn(2, ' ');
            let file = parts.next().unwrap_or_default();
            let path = beside.join(file).display().to_string();
            match parts.next() {
                Some(rest) => format!("{path} {rest}"),
                None => path,
            }
        }
        None => word.to_owned(),
    }
}

fn expand(word: &str, paths: &str, uris: &str, current: &Path, first: &str) -> String {
    let mut out = String::new();
    let mut chars = word.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('F') => out.push_str(paths),
            Some('U') => out.push_str(uris),
            Some('P') => out.push_str(&current.display().to_string()),
            Some('N' | 'f') => out.push_str(first),
            Some('p') => out.push_str(&file_name(current)),
            Some('%') | None => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out
}

/// Splits a command line into words at spaces outside single or double quotes, which are removed.
fn split_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                started = false;
            }
            (_, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// The keys of one `[name]` section of an INI file; a repeated key keeps its first value.
fn section(text: &str, name: &str) -> Option<HashMap<String, String>> {
    let mut inside = false;
    let mut found = false;
    let mut keys = HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = header == name;
            found |= inside;
            continue;
        }
        if let (true, Some((key, value))) = (inside, line.split_once('=')) {
            keys.entry(key.trim().to_owned())
                .or_insert_with(|| value.trim().to_owned());
        }
    }
    found.then_some(keys)
}

#[path = "user_actions_conditions.rs"]
mod conditions;

#[cfg(test)]
#[path = "user_actions_tests.rs"]
mod tests;
