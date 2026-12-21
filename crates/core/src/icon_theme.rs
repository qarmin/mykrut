//! Icons of the system icon theme, after the freedesktop Icon Theme Specification: a theme is read from
//! `index.theme` in every base directory that has it, its `Inherits` chain is followed and `hicolor` comes last.
//! The directories of each theme are listed once, so a lookup is a few hash lookups and no disk access.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use tracing::debug;

pub const FALLBACK_THEME: &str = "hicolor";
/// The theme GTK falls back to when no theme is configured.
pub const DEFAULT_THEME: &str = "Adwaita";
const INDEX_FILE: &str = "index.theme";
const THEME_SECTION: &str = "Icon Theme";
const DEFAULT_THRESHOLD: u32 = 2;
/// A broken `Inherits` cycle in a theme must not hang the loader.
const MAX_THEMES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconFormat {
    Svg,
    Png,
}

impl IconFormat {
    fn from_extension(ext: &str) -> Option<Self> {
        if ext.eq_ignore_ascii_case("svg") {
            Some(Self::Svg)
        } else if ext.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else {
            None
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconFile {
    pub path: PathBuf,
    pub format: IconFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirKind {
    Fixed,
    Scalable,
    Threshold,
}

#[derive(Clone, Debug)]
struct ThemeDir {
    kind: DirKind,
    size: u32,
    min: u32,
    max: u32,
    threshold: u32,
    scale: u32,
}

impl ThemeDir {
    fn from_section(keys: &HashMap<String, String>) -> Option<Self> {
        let number = |key: &str| keys.get(key).and_then(|v| v.trim().parse::<u32>().ok());
        let size = number("Size")?;
        let kind = match keys.get("Type").map(|v| v.trim()) {
            Some("Fixed") => DirKind::Fixed,
            Some("Scalable") => DirKind::Scalable,
            _ => DirKind::Threshold,
        };
        Some(Self {
            kind,
            size,
            min: number("MinSize").unwrap_or(size),
            max: number("MaxSize").unwrap_or(size),
            threshold: number("Threshold").unwrap_or(DEFAULT_THRESHOLD),
            scale: number("Scale").unwrap_or(1).max(1),
        })
    }

    /// `DirectorySizeDistance` of the specification, in device pixels.
    fn distance(&self, size: u32, scale: u32) -> u32 {
        let wanted = size * scale;
        let (low, high) = match self.kind {
            DirKind::Fixed => (self.size, self.size),
            DirKind::Scalable => (self.min, self.max),
            DirKind::Threshold => (self.size.saturating_sub(self.threshold), self.size + self.threshold),
        };
        let (low, high) = (low * self.scale, high * self.scale);
        if wanted < low {
            low - wanted
        } else {
            wanted.saturating_sub(high)
        }
    }
}

/// One theme spread over the base directories: its directories and, per icon name, where files of it are.
#[derive(Debug, Default)]
struct Theme {
    name: String,
    dirs: Vec<ThemeDir>,
    icons: HashMap<String, Vec<(usize, PathBuf, IconFormat)>>,
    inherits: Vec<String>,
}

impl Theme {
    fn load(name: &str, bases: &[PathBuf]) -> Option<Self> {
        let index_path = bases
            .iter()
            .map(|b| b.join(name).join(INDEX_FILE))
            .find(|p| p.is_file())?;
        let index = std::fs::read_to_string(&index_path).ok()?;
        let sections = parse_ini(&index);
        let head = sections.get(THEME_SECTION)?;
        let list = |key: &str| -> Vec<String> {
            head.get(key)
                .map(|v| {
                    v.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut subdirs = list("Directories");
        subdirs.extend(list("ScaledDirectories"));
        let mut theme = Self {
            name: name.to_owned(),
            inherits: list("Inherits"),
            ..Self::default()
        };
        for subdir in subdirs {
            let Some(dir) = sections.get(&subdir).and_then(ThemeDir::from_section) else {
                continue;
            };
            let index = theme.dirs.len();
            theme.dirs.push(dir);
            for base in bases {
                theme.scan(index, &base.join(name).join(&subdir));
            }
        }
        debug!(
            theme = name,
            dirs = theme.dirs.len(),
            icons = theme.icons.len(),
            "icon theme indexed"
        );
        Some(theme)
    }

    fn scan(&mut self, dir_index: usize, dir: &Path) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let (Some(stem), Some(format)) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension()
                    .and_then(|e| e.to_str())
                    .and_then(IconFormat::from_extension),
            ) else {
                continue;
            };
            self.icons
                .entry(stem.to_owned())
                .or_default()
                .push((dir_index, path, format));
        }
    }

    /// `LookupIcon` of the specification: an exact size match, else the closest file of the theme. Among files
    /// equally close an SVG wins.
    fn lookup(&self, name: &str, size: u32, scale: u32, formats: &[IconFormat]) -> Option<IconFile> {
        let candidates = self.icons.get(name)?;
        candidates
            .iter()
            .filter(|(_, _, format)| formats.contains(format))
            .filter_map(|(dir, path, format)| Some((self.dirs.get(*dir)?, path, *format)))
            .min_by_key(|(dir, _, format)| (dir.distance(size, scale), *format != IconFormat::Svg))
            .map(|(_, path, format)| IconFile {
                path: path.clone(),
                format,
            })
    }
}

/// A theme with its whole inheritance chain, plus the unthemed icons of `/usr/share/pixmaps`.
#[derive(Debug, Default)]
pub struct IconThemes {
    chain: Vec<Theme>,
    pixmaps: Vec<PathBuf>,
}

impl IconThemes {
    /// `bases` are the icon base directories in priority order ([`base_dirs`]); `pixmaps` the directories of
    /// unthemed icons. A theme that is not found still leaves `hicolor`.
    pub fn load(name: &str, bases: &[PathBuf], pixmaps: Vec<PathBuf>) -> Self {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut queue = vec![name.to_owned()];
        while let Some(next) = queue.pop() {
            if chain.len() >= MAX_THEMES || !seen.insert(next.clone()) || next == FALLBACK_THEME {
                continue;
            }
            if let Some(theme) = Theme::load(&next, bases) {
                queue.extend(theme.inherits.iter().rev().cloned());
                chain.push(theme);
            }
        }
        if let Some(hicolor) = Theme::load(FALLBACK_THEME, bases) {
            chain.push(hicolor);
        }
        Self { chain, pixmaps }
    }

    /// The system theme ([`configured_theme`] or [`DEFAULT_THEME`]) from the standard directories.
    pub fn system() -> Self {
        let name = configured_theme().unwrap_or_else(|| DEFAULT_THEME.to_owned());
        Self::load(&name, &base_dirs(), vec![PathBuf::from("/usr/share/pixmaps")])
    }

    pub fn theme_names(&self) -> impl Iterator<Item = &str> {
        self.chain.iter().map(|t| t.name.as_str())
    }

    /// The first of `names` (most specific first) that any theme of the chain has, at the size closest to `size`
    /// logical pixels; only files of `formats` count.
    pub fn lookup(&self, names: &[&str], size: u32, scale: u32, formats: &[IconFormat]) -> Option<IconFile> {
        names.iter().find_map(|name| {
            self.chain
                .iter()
                .find_map(|theme| theme.lookup(name, size, scale, formats))
                .or_else(|| self.pixmap(name, formats))
        })
    }

    fn pixmap(&self, name: &str, formats: &[IconFormat]) -> Option<IconFile> {
        self.pixmaps.iter().find_map(|dir| {
            formats.iter().find_map(|format| {
                let path = dir.join(format!("{name}.{}", format.extension()));
                path.is_file().then_some(IconFile { path, format: *format })
            })
        })
    }
}

/// Icon base directories in the order of the specification: `~/.icons`, `$XDG_DATA_HOME/icons`, then
/// `$XDG_DATA_DIRS/icons`.
pub fn base_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".icons"));
    }
    if let Some(data) = dirs::data_dir() {
        dirs.push(data.join("icons"));
    }
    dirs.extend(data_dirs().into_iter().map(|d| d.join("icons")));
    dirs
}

/// `$XDG_DATA_DIRS` or its default.
pub fn data_dirs() -> Vec<PathBuf> {
    let raw = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let raw = if raw.trim().is_empty() {
        "/usr/local/share:/usr/share"
    } else {
        raw.as_str()
    };
    raw.split(':').filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

/// The icon theme the desktop is set to: GTK 4 and GTK 3 `settings.ini`, KDE's `kdeglobals`, then
/// `~/.gtkrc-2.0`. GNOME and Cinnamon keep theirs in dconf, see [`gsettings_theme`].
pub fn configured_theme() -> Option<String> {
    let config = dirs::config_dir()?;
    theme_from_config(&config, dirs::home_dir().as_deref()).or_else(gsettings_theme)
}

fn theme_from_config(config: &Path, home: Option<&Path>) -> Option<String> {
    let ini_value = |path: PathBuf, section: &str, key: &str| -> Option<String> {
        let text = std::fs::read_to_string(path).ok()?;
        let value = parse_ini(&text).get(section)?.get(key)?.trim().to_owned();
        (!value.is_empty()).then_some(value)
    };
    ini_value(config.join("gtk-4.0/settings.ini"), "Settings", "gtk-icon-theme-name")
        .or_else(|| ini_value(config.join("gtk-3.0/settings.ini"), "Settings", "gtk-icon-theme-name"))
        .or_else(|| ini_value(config.join("kdeglobals"), "Icons", "Theme"))
        .or_else(|| {
            let text = std::fs::read_to_string(home?.join(".gtkrc-2.0")).ok()?;
            text.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                let value = value.trim().trim_matches('"');
                (key.trim() == "gtk-icon-theme-name" && !value.is_empty()).then(|| value.to_owned())
            })
        })
}

/// GNOME and Cinnamon keep the theme in dconf; `gsettings` reads it (absent outside those desktops).
pub fn gsettings_theme() -> Option<String> {
    const SCHEMAS: [&str; 2] = ["org.gnome.desktop.interface", "org.cinnamon.desktop.interface"];
    SCHEMAS.iter().find_map(|schema| {
        let out = std::process::Command::new("gsettings")
            .args(["get", schema, "icon-theme"])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        let value = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_owned();
        (out.status.success() && !value.is_empty()).then_some(value)
    })
}

/// Sections of an INI file (`index.theme`, `settings.ini`): section name to key to value; comments and lines
/// without `=` are skipped, a key repeated in one section keeps its first value.
fn parse_ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.to_owned());
            continue;
        }
        if let (Some(section), Some((key, value))) = (&current, line.split_once('=')) {
            sections
                .entry(section.clone())
                .or_default()
                .entry(key.trim().to_owned())
                .or_insert_with(|| value.trim().to_owned());
        }
    }
    sections
}

#[cfg(test)]
#[path = "icon_theme_tests.rs"]
mod tests;
