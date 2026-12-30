//! Installed-application lookup and launching for "Open with": .desktop parsing, mimeapps.list defaults.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
};

use mykrut_core::{
    exec_line::{self, Owner},
    mime_tree::{canonical, lineage},
};
use thiserror::Error;

use crate::{mime_apps::AppDirs, spawn::StartError};

pub fn mime_for(path: &Path) -> Option<String> {
    mykrut_core::local_fs::mime_of(path).map(str::to_owned)
}

/// One installed application that can be offered in the "Open with" dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopApp {
    /// `.desktop` file name, e.g. `org.gnome.gedit.desktop`.
    pub id: String,
    pub name: String,
    /// Raw `Exec=` line (field codes still present; expanded at launch time).
    pub exec: String,
    /// True when the app declares this MIME type in its `MimeType=`.
    pub recommended: bool,
    /// `Icon=`: a name in the icon theme or an absolute path.
    pub icon: Option<String>,
    /// `Terminal=true`: it talks through a terminal.
    pub terminal: bool,
    /// `Path=`: the folder it is started in.
    pub folder: Option<PathBuf>,
    /// The `.desktop` file; none for a command the user typed.
    pub file: Option<PathBuf>,
}

impl DesktopApp {
    /// A command line typed by the user; the files are appended when it does not say where they go.
    pub fn typed(line: &str) -> Self {
        let exec = if exec_line::names_files(line) {
            line.to_owned()
        } else {
            format!("{line} %F")
        };
        Self {
            name: line.to_owned(),
            exec,
            ..Self::default()
        }
    }

    /// The name in a list of applications, marked when it is the default one or declares the type of the file.
    pub fn listed_name(&self, default_id: Option<&str>) -> String {
        let name = [("name", self.name.as_str())];
        if default_id == Some(self.id.as_str()) {
            crate::i18n::trf("{name} (default)", &name)
        } else if self.recommended {
            crate::i18n::trf("{name} (recommended)", &name)
        } else {
            self.name.clone()
        }
    }
}

struct DesktopEntry {
    name: String,
    exec: String,
    mime_types: Vec<String>,
    show: bool,
    icon: Option<String>,
    terminal: bool,
    folder: Option<PathBuf>,
}

/// Parse the `[Desktop Entry]` group for the fields the picker needs. Returns
/// `None` for entries with no `Exec`.
fn parse_desktop_entry(path: &Path) -> Option<DesktopEntry> {
    let raw = std::fs::read_to_string(path).ok()?;
    let lang_pref = current_lang_prefix();
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut localized_name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut type_app = false;
    let mut hidden = false;
    let mut mime_types: Vec<String> = Vec::new();
    let mut icon: Option<String> = None;
    let mut terminal = false;
    let mut folder: Option<PathBuf> = None;

    for line in raw.lines() {
        let line = line.trim_end();
        if line.starts_with('[') && line.ends_with(']') {
            // Only the first [Desktop Entry] group matters; stop at the next.
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Name" => name = Some(value.to_string()),
            "Exec" => exec = Some(exec_line::unescape(value)),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "Path" => folder = Some(PathBuf::from(value)).filter(|p| p.is_dir()),
            "Icon" => icon = Some(value.trim().to_string()).filter(|i| !i.is_empty()),
            "Type" => type_app = value == "Application",
            "NoDisplay" | "Hidden" => hidden |= value.eq_ignore_ascii_case("true"),
            "MimeType" => mime_types = value.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            _ => {
                if let Some(rest) = key.strip_prefix("Name[")
                    && let (Some(locale), Some(pref)) = (rest.strip_suffix(']'), lang_pref.as_ref())
                    && (locale == pref || locale.starts_with(&format!("{pref}_")))
                {
                    localized_name = Some(value.to_string());
                }
            }
        }
    }

    let exec = exec?;
    if exec.trim().is_empty() {
        return None;
    }
    Some(DesktopEntry {
        name: localized_name.or(name).unwrap_or_else(|| "(unnamed)".to_string()),
        exec,
        mime_types,
        show: type_app && !hidden,
        icon,
        terminal,
        folder,
    })
}

/// How well an application fits a type, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// It declares the type, or the user added it.
    Exact,
    /// It declares what the type is a kind of: a text editor for a script.
    Kind,
    Other,
}

struct Wanted {
    kinds: Vec<String>,
    added: Vec<String>,
    removed: Vec<String>,
}

impl Wanted {
    fn new(mime: &str, dirs: &AppDirs) -> Self {
        let (added, removed) = dirs.changes_for(mime);
        Self {
            kinds: lineage(mime),
            added,
            removed,
        }
    }

    fn fit(&self, id: &String, declared: &[String]) -> Fit {
        if self.added.contains(id) {
            return Fit::Exact;
        }
        if self.removed.contains(id) {
            return Fit::Other;
        }
        let at = self
            .kinds
            .iter()
            .position(|kind| declared.iter().any(|t| canonical(t) == kind));
        match at {
            Some(0) => Fit::Exact,
            Some(_) => Fit::Kind,
            None => Fit::Other,
        }
    }
}

/// The `.desktop` files of a folder with their ids; those in a folder inside have its name in the id.
fn desktop_files(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        let id = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if path.extension().is_some_and(|e| e == "desktop") {
            out.push((id, path));
        } else if prefix.is_empty() && path.is_dir() {
            desktop_files(&path, &format!("{id}-"), out);
        }
    }
}

/// Enumerate installed applications, marking those that open `mime` as recommended. These come first, the ones made
/// for the very type before the ones for its kind, then by name. Honours XDG directory precedence (first occurrence
/// of a given `.desktop` id wins).
pub fn apps_for_mime(mime: Option<&str>) -> Vec<DesktopApp> {
    let dirs = AppDirs::of_the_system();
    let wanted = mime.map(|mime| Wanted::new(mime, &dirs));
    let mut files = Vec::new();
    for dir in dirs.applications() {
        desktop_files(dir, "", &mut files);
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut found: Vec<(Fit, DesktopApp)> = Vec::new();
    for (id, path) in files {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(entry) = parse_desktop_entry(&path).filter(|entry| entry.show) else {
            continue;
        };
        let fit = wanted
            .as_ref()
            .map_or(Fit::Other, |wanted| wanted.fit(&id, &entry.mime_types));
        let app = DesktopApp {
            id,
            name: entry.name,
            exec: entry.exec,
            recommended: fit != Fit::Other,
            icon: entry.icon,
            terminal: entry.terminal,
            folder: entry.folder,
            file: Some(path),
        };
        found.push((fit, app));
    }
    found.sort_by_cached_key(|(fit, app)| (*fit, app.name.to_lowercase()));
    found.into_iter().map(|(_, app)| app).collect()
}

/// Resolve the current default `.desktop` id for `mime`, if any.
pub fn default_desktop_id(mime: &str) -> Option<String> {
    AppDirs::of_the_system().default_for(mime)
}

#[derive(Debug, Error)]
pub enum DefaultAppError {
    #[error("no XDG config dir")]
    NoConfigDir,
    #[error("create {}: {source}", path.display())]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// Persist `id` as the default application for `mime`.
pub fn set_default(mime: &str, id: &str) -> Result<(), DefaultAppError> {
    AppDirs::of_the_system().set_default(mime, id)
}

/// Starts `app` on `paths`: once, or once for each file when it takes a single one.
pub fn launch(app: &DesktopApp, paths: &[PathBuf]) -> Result<(), StartError> {
    if crate::mock::is_mock() {
        return Err(StartError::MockMode);
    }
    let owner = Owner {
        name: &app.name,
        icon: app.icon.as_deref(),
        file: app.file.as_deref(),
    };
    let commands = exec_line::commands(&app.exec, owner, paths);
    if commands.is_empty() {
        return Err(StartError::NoProgram);
    }
    for args in commands {
        let mut args = args.into_iter();
        let mut command = Command::new(args.next().unwrap_or_default());
        command.args(args);
        if let Some(folder) = &app.folder {
            command.current_dir(folder);
        }
        if app.terminal {
            crate::spawn::run_command_in_terminal(&command)?;
        } else {
            crate::spawn::start(command)?;
        }
    }
    Ok(())
}

/// Display name of the default application for `path`, if there is one.
pub fn default_app_name(path: &Path) -> Option<String> {
    let dirs = AppDirs::of_the_system();
    let file = dirs.find(&dirs.default_for(&mime_for(path)?)?)?;
    parse_desktop_entry(&file).map(|e| e.name)
}

/// Sample applications for mock mode and tests, which must not depend on what the machine has installed.
pub const SAMPLE_APPS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/apps");

pub fn sandboxed() -> bool {
    crate::mock::is_mock() || cfg!(test)
}

fn current_lang_prefix() -> Option<String> {
    let lang = std::env::var("LANG").ok()?;
    // "pl_PL.UTF-8" → "pl"
    let trimmed = lang.split(&['.', '_'][..]).next()?;
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_is_parsed_and_hidden_ones_are_not_shown() {
        let dir = crate::tests::test_root().join(format!("mykrut-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shown = dir.join("a.desktop");
        std::fs::write(
            &shown,
            "[Desktop Entry]\nType=Application\nName=Vim\nExec=vim %F\nMimeType=text/plain;\n",
        )
        .unwrap();
        let hidden = dir.join("b.desktop");
        std::fs::write(
            &hidden,
            "[Desktop Entry]\nType=Application\nName=H\nExec=h\nNoDisplay=true\n",
        )
        .unwrap();
        let entry = parse_desktop_entry(&shown).unwrap();
        assert!(entry.show && entry.name == "Vim" && entry.mime_types == ["text/plain"]);
        assert!(!parse_desktop_entry(&hidden).unwrap().show);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
