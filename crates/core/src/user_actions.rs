//! Menu entries defined by files in Nemo's `.nemo_action` format, so actions written for Nemo show up in mykrut
//! unchanged. Every key of Nemo's sample file is read but `Comment` (a tooltip, which the menus cannot show) and
//! `EscapeSpaces` (it does nothing in Nemo either).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(crate) use self::exec::words_beside;
use self::{
    conditions::{Condition, Place},
    exec::Tokens,
    rules::PathRules,
};

pub const ACTION_EXTENSION: &str = "nemo_action";
const SECTION: &str = "Nemo Action";
const LIST_SEPARATOR: char = ';';
/// Extension words with a meaning of their own in `Extensions`.
const EXT_ANY: &str = "any";
const EXT_DIR: &str = "dir";
const EXT_NO_DIRS: &str = "nodirs";
const EXT_NONE: &str = "none";

/// `<file>` is a picture in the folder of the action, like a program in `Exec`.
fn icon_beside(icon: &str, beside: &Path) -> String {
    icon.strip_prefix('<')
        .and_then(|icon| icon.strip_suffix('>'))
        .map_or_else(|| icon.to_owned(), |file| beside.join(file).display().to_string())
}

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

    /// `text` in these quotes, for a place where they are kept.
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

/// Which menu asks for actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuPlace {
    #[default]
    Files,
    /// A folder in the sidebar; only the actions that ask for it show there.
    Sidebar,
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub selected: &'a [Target<'a>],
    /// The folder shown.
    pub current: &'a Path,
    pub desktop: Option<&'a Path>,
    /// Where removable devices are mounted.
    pub removable: &'a [PathBuf],
    pub menu: MenuPlace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserAction {
    /// The `.nemo_action` file; `<file>` in `Exec` is relative to its folder.
    pub file: PathBuf,
    name: String,
    /// The name of an icon of the icon theme, or a file.
    pub icon: Option<String>,
    exec: String,
    selection: SelectionRule,
    extensions: Vec<String>,
    mimetypes: Vec<String>,
    separator: String,
    quote: Quote,
    /// The program needs a terminal window.
    pub terminal: bool,
    scheme: Option<String>,
    locations: PathRules,
    files: PathRules,
    conditions: Vec<Condition>,
}

impl UserAction {
    /// The action of one file, or `None` when it is inactive, malformed, needs a missing program or has a condition
    /// that mykrut does not know. `language` (such as `pl`) picks a translated name.
    pub fn parse(file: &Path, text: &str, language: Option<&str>) -> Option<Self> {
        let keys = section(text, SECTION)?;
        let get = |key: &str| keys.get(key).map(String::as_str);
        let beside = file.parent().unwrap_or_else(|| Path::new("/"));
        let is = |key: &str, value: &str| get(key).is_some_and(|v| v.eq_ignore_ascii_case(value));
        if is("Active", "false") {
            return None;
        }
        let list =
            |key: &str| -> Vec<String> { get(key).map_or_default(|v| split_list(v).map(str::to_owned).collect()) };
        if !list("Dependencies").iter().all(|program| dependency_met(program)) {
            return None;
        }
        let extensions: Vec<String> = list("Extensions").iter().map(|e| e.to_ascii_lowercase()).collect();
        let mimetypes = list("Mimetypes");
        if extensions.is_empty() && mimetypes.is_empty() {
            return None;
        }
        let home = dirs::home_dir();
        let rules = |key: &str| get(key).map_or_default(|list| PathRules::parse(list, home.as_deref()));
        let translated = language.and_then(|language| get(&format!("Name[{language}]")));
        Some(Self {
            file: file.to_path_buf(),
            name: translated.or_else(|| get("Name"))?.to_owned(),
            icon: ["Icon-Name", "Stock-Id"]
                .into_iter()
                .find_map(|key| get(key).filter(|icon| !icon.is_empty()))
                .map(|icon| icon_beside(icon, beside)),
            exec: get("Exec")?.to_owned(),
            selection: SelectionRule::parse(get("Selection")?)?,
            extensions,
            mimetypes,
            separator: get("Separator").map_or_else(|| " ".to_owned(), str::to_owned),
            quote: get("Quote").map_or(Quote::None, Quote::parse),
            terminal: is("Terminal", "true"),
            scheme: get("UriScheme").map(str::to_owned),
            locations: rules("Locations"),
            files: rules("Files"),
            conditions: conditions::parse(get("Conditions").unwrap_or_default(), beside)?,
        })
    }

    /// The name with its tokens filled in.
    pub fn label(&self, scene: &Scene) -> String {
        Tokens {
            selected: scene.selected.iter().map(|t| t.path).collect(),
            current: scene.current,
        }
        .fill(&self.name)
    }

    /// Whether the action is offered: the number of selected items fits `Selection`, every item fits `Extensions` or
    /// `Mimetypes` and `Files`, the folder fits `UriScheme` and `Locations`, and all `Conditions` hold. Those may run
    /// programs, so they come last.
    pub fn applies(&self, scene: &Scene) -> bool {
        self.shows_in(scene.menu)
            && self.selection.accepts(scene.selected.len())
            && scene
                .selected
                .iter()
                .all(|target| self.fits(target) && self.files.allow(target.path))
            && self
                .scheme
                .as_ref()
                .is_none_or(|scheme| *scheme == rules::scheme_of(scene.current))
            && self.locations.allow(scene.current)
            && self.conditions.iter().all(|condition| condition.holds(scene))
    }

    fn shows_in(&self, menu: MenuPlace) -> bool {
        let sidebar = self.conditions.iter().find_map(|condition| match condition {
            Condition::Sidebar(place) => Some(*place),
            _ => None,
        });
        match menu {
            MenuPlace::Files => sidebar != Some(Place::SidebarOnly),
            MenuPlace::Sidebar => sidebar.is_some(),
        }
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

    /// The command of `Exec` with its tokens filled in (no shell); `<file>` names a program beside the action.
    pub fn command(&self, selected: &[PathBuf], current: &Path) -> Option<Command> {
        let beside = self.file.parent().unwrap_or_else(|| Path::new("/"));
        let (line, program) = exec::program_beside(&self.exec, beside);
        let tokens = Tokens {
            selected: selected.iter().map(PathBuf::as_path).collect(),
            current,
        };
        let mut args = exec::arguments(&line, &tokens, self.quote, &self.separator).into_iter();
        let program = match program {
            Some(program) => program,
            None => args.next()?.into(),
        };
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(current)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(command)
    }
}

/// Every valid action in `dirs` (the first folder wins for a file name), sorted by label.
pub fn load(dirs: &[PathBuf], language: Option<&str>) -> Vec<UserAction> {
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
                .and_then(|text| UserAction::parse(&path, &text, language))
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

fn split_list(list: &str) -> impl Iterator<Item = &str> {
    list.split(LIST_SEPARATOR).map(str::trim).filter(|s| !s.is_empty())
}

/// `program` is installed, `!program` is not.
fn dependency_met(dependency: &str) -> bool {
    match dependency.strip_prefix('!') {
        Some(program) => !on_path(program),
        None => on_path(dependency),
    }
}

pub(crate) fn on_path(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).exists();
    }
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// The keys of one `[name]` section of an INI file; a repeated key keeps its first value.
pub(crate) fn section(text: &str, name: &str) -> Option<HashMap<String, String>> {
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
                .or_insert_with(|| unescape(value.trim()));
        }
    }
    found.then_some(keys)
}

/// The escapes of a key file; a backslash before anything else stays, for the quoting of `Exec`.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') | None => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
        }
    }
    out
}

#[path = "user_actions_conditions.rs"]
mod conditions;
#[path = "user_actions_exec.rs"]
mod exec;
#[path = "user_actions_rules.rs"]
mod rules;

#[cfg(test)]
#[path = "user_actions_tests.rs"]
mod tests;
