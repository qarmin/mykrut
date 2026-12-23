//! Installed-application lookup and launching for "Open with": .desktop parsing, mimeapps.list defaults.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use thiserror::Error;

pub fn mime_for(path: &Path) -> Option<String> {
    mime_guess::from_path(path).first().map(|m| m.essence_str().to_string())
}

/// One installed application that can be offered in the "Open with" dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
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
}

impl DesktopApp {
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
            "Exec" => exec = Some(value.to_string()),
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
    })
}

/// Enumerate installed applications, marking those that declare `mime` as
/// recommended. Recommended apps sort first, then alphabetical. Honours XDG
/// directory precedence (first occurrence of a given `.desktop` id wins).
pub fn apps_for_mime(mime: Option<&str>) -> Vec<DesktopApp> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<DesktopApp> = Vec::new();

    for dir in application_dirs() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue; // already provided by a higher-precedence dir
            }
            let Some(de) = parse_desktop_entry(&path) else {
                continue;
            };
            if !de.show {
                continue;
            }
            let recommended = mime.is_some_and(|m| de.mime_types.iter().any(|t| t == m));
            out.push(DesktopApp {
                id,
                name: de.name,
                exec: de.exec,
                recommended,
                icon: de.icon,
            });
        }
    }

    out.sort_by(|a, b| {
        b.recommended
            .cmp(&a.recommended)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// Resolve the current default `.desktop` id for `mime`, if any.
pub fn default_desktop_id(mime: &str) -> Option<String> {
    find_default_desktop_id(mime)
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
    #[error("write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("MOCK mode: programs are not launched")]
    MockMode,
    #[error("empty Exec line")]
    EmptyExec,
    #[error("spawn {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

/// Persist `id` as the default application for `mime` in
/// `$XDG_CONFIG_HOME/mimeapps.list`, preserving the rest of the file.
pub fn set_default(mime: &str, id: &str) -> Result<(), DefaultAppError> {
    let dir = crate::settings::config_home().ok_or(DefaultAppError::NoConfigDir)?;
    let path = dir.join("mimeapps.list");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let updated = upsert_default_app(&existing, mime, id);
    std::fs::create_dir_all(&dir).map_err(|source| DefaultAppError::CreateDir {
        path: dir.clone(),
        source,
    })?;
    std::fs::write(&path, updated).map_err(|source| DefaultAppError::Write {
        path: path.clone(),
        source,
    })?;
    Ok(())
}

/// Insert/replace `mime=id` under `[Default Applications]`, leaving every other
/// line of the file untouched. Appends the section if it doesn't exist.
fn upsert_default_app(content: &str, mime: &str, id: &str) -> String {
    let new_line = format!("{mime}={id}");
    let prefix = format!("{mime}=");
    let is_header = |l: &str| l.trim().starts_with('[') && l.trim().ends_with(']');
    let mut out: Vec<String> = Vec::new();
    let (mut in_section, mut seen_section, mut done) = (false, false, false);
    for line in content.lines() {
        if is_header(line) {
            if in_section && !done {
                out.push(new_line.clone());
                done = true;
            }
            in_section = line.trim() == "[Default Applications]";
            seen_section |= in_section;
        } else if in_section && line.trim_start().starts_with(&prefix) {
            out.push(new_line.clone());
            done = true;
            continue;
        }
        out.push(line.to_owned());
    }
    if !done {
        if !seen_section {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push("[Default Applications]".to_owned());
        }
        out.push(new_line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Launch `exec` (a `.desktop` Exec line) on `paths`, expanding the file-list
/// field codes. Unknown `%` codes are dropped. Spawns detached.
pub fn launch(exec: &str, paths: &[PathBuf]) -> Result<(), DefaultAppError> {
    if crate::mock::is_mock() {
        return Err(DefaultAppError::MockMode);
    }
    let argv = build_argv(exec, paths);
    let (program, args) = argv.split_first().ok_or(DefaultAppError::EmptyExec)?;
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|source| DefaultAppError::Spawn {
            program: program.clone(),
            source,
        })?;
    Ok(())
}

fn build_argv(exec: &str, paths: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tok in exec.split_whitespace() {
        match tok {
            "%f" | "%u" => {
                if let Some(p) = paths.first() {
                    out.push(p.display().to_string());
                }
            }
            "%F" | "%U" => out.extend(paths.iter().map(|p| p.display().to_string())),
            // Drop the remaining field codes (%i icon, %c name, %k path, %%, ...).
            t if t.starts_with('%') => {}
            t => out.push(t.to_string()),
        }
    }
    out
}

fn find_default_desktop_id(mime: &str) -> Option<String> {
    let candidates = mimeapps_list_candidates();
    for path in candidates {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(id) = parse_mimeapps_default(&raw, mime) {
            return Some(id);
        }
    }
    None
}

fn mimeapps_list_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(home) = crate::settings::config_home() {
        out.push(home.join("mimeapps.list"));
    }
    if let Some(data_home) = dirs::data_local_dir() {
        out.push(data_home.join("applications").join("mimeapps.list"));
    }
    if sandboxed() {
        return out;
    }
    out.push(PathBuf::from("/usr/local/share/applications/mimeapps.list"));
    out.push(PathBuf::from("/usr/share/applications/mimeapps.list"));
    out
}

/// Parse the INI-ish mimeapps.list for the first value under
/// `[Default Applications]` matching `mime`. Values can be
/// semicolon-separated lists; we take the first id.
fn parse_mimeapps_default(raw: &str, mime: &str) -> Option<String> {
    let mut in_section = false;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line == "[Default Applications]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == mime {
            let id = value.split(';').next()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            return Some(id);
        }
    }
    None
}

/// Display name of the default application for `path`, if one is configured and installed.
pub fn default_app_name(path: &Path) -> Option<String> {
    let id = default_desktop_id(&mime_for(path)?)?;
    application_dirs()
        .into_iter()
        .find_map(|dir| parse_desktop_entry(&dir.join(&id)))
        .map(|e| e.name)
}

/// Sample applications for mock mode and tests, which must not depend on what the machine has installed.
const SAMPLE_APPS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/apps");

fn sandboxed() -> bool {
    crate::mock::is_mock() || cfg!(test)
}

fn application_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(p) = dirs::data_local_dir() {
        out.push(p.join("applications"));
    }
    if sandboxed() {
        out.push(PathBuf::from(SAMPLE_APPS_DIR));
        return out;
    }
    let xdg_data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for d in xdg_data_dirs.split(':').filter(|s| !s.is_empty()) {
        out.push(PathBuf::from(d).join("applications"));
    }
    out.push(PathBuf::from("/usr/local/share/applications"));
    out.push(PathBuf::from("/usr/share/applications"));
    out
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
    fn parses_default_applications_section() {
        let raw = "[Added Associations]\nfoo=bar.desktop\n[Default Applications]\ntext/plain=gedit.desktop;\nimage/jpeg=eog.desktop;feh.desktop;\n";
        assert_eq!(
            parse_mimeapps_default(raw, "text/plain").as_deref(),
            Some("gedit.desktop")
        );
        assert_eq!(
            parse_mimeapps_default(raw, "image/jpeg").as_deref(),
            Some("eog.desktop")
        );
        assert_eq!(parse_mimeapps_default(raw, "foo"), None);
    }

    #[test]
    fn upsert_replaces_or_appends_without_touching_other_lines() {
        let raw = "[Default Applications]\na/b=x.desktop\n[Added Associations]\nk=v\n";
        let out = upsert_default_app(raw, "a/b", "y.desktop");
        assert_eq!(
            out,
            "[Default Applications]\na/b=y.desktop\n[Added Associations]\nk=v\n"
        );
        let out = upsert_default_app(raw, "c/d", "z.desktop");
        assert_eq!(
            out,
            "[Default Applications]\na/b=x.desktop\nc/d=z.desktop\n[Added Associations]\nk=v\n"
        );
        assert_eq!(
            upsert_default_app("", "c/d", "z.desktop"),
            "[Default Applications]\nc/d=z.desktop\n"
        );
    }

    #[test]
    fn argv_expands_file_codes_and_drops_unknown_ones() {
        let paths = vec![PathBuf::from("/a b"), PathBuf::from("/c")];
        assert_eq!(build_argv("vim %F", &paths), ["vim", "/a b", "/c"]);
        assert_eq!(build_argv("eog %f %i", &paths), ["eog", "/a b"]);
    }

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
