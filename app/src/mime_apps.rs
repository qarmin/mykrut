//! Which application opens a type: the `mimeapps.list` files of the user, the desktop and the system, and the
//! `mimeinfo.cache` of the installed applications, in the order of the freedesktop specification.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mykrut_core::mime_tree::lineage;

use crate::default_app::{DefaultAppError, SAMPLE_APPS_DIR, sandboxed};

const LIST_NAME: &str = "mimeapps.list";
const CACHE_NAME: &str = "mimeinfo.cache";
const APPLICATIONS: &str = "applications";
const DEFAULTS: &str = "[Default Applications]";
const ADDED: &str = "[Added Associations]";
const REMOVED: &str = "[Removed Associations]";
const CACHED: &str = "[MIME Cache]";
const SYSTEM_CONFIG_DIRS: &str = "/etc/xdg";
const SYSTEM_DATA_DIRS: &str = "/usr/local/share:/usr/share";

/// Where the lists and the applications are, the most important first.
#[derive(Clone, Debug, Default)]
pub struct AppDirs {
    config: Vec<PathBuf>,
    /// The `applications` folders.
    applications: Vec<PathBuf>,
    /// The desktops running, as in `XDG_CURRENT_DESKTOP`: `x-cinnamon-mimeapps.list` goes before `mimeapps.list`.
    desktops: Vec<String>,
}

fn split_paths(value: Option<String>, default: &str) -> Vec<PathBuf> {
    let value = value.filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_owned());
    let mut seen = HashSet::new();
    let paths = value.split(':').filter(|p| !p.is_empty()).map(PathBuf::from);
    paths.filter(|p| seen.insert(p.clone())).collect()
}

impl AppDirs {
    /// Those of the machine; mock mode and tests see only the user's own and the sample applications.
    pub fn of_the_system() -> Self {
        let mut dirs = Self {
            config: crate::settings::config_home().into_iter().collect(),
            applications: dirs::data_local_dir()
                .map(|d| d.join(APPLICATIONS))
                .into_iter()
                .collect(),
            desktops: Vec::new(),
        };
        if sandboxed() {
            dirs.applications.push(PathBuf::from(SAMPLE_APPS_DIR));
            return dirs;
        }
        let var = |name: &str| std::env::var(name).ok();
        dirs.config
            .extend(split_paths(var("XDG_CONFIG_DIRS"), SYSTEM_CONFIG_DIRS));
        let data = split_paths(var("XDG_DATA_DIRS"), SYSTEM_DATA_DIRS);
        dirs.applications.extend(data.into_iter().map(|d| d.join(APPLICATIONS)));
        let desktops = var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        dirs.desktops = desktops
            .split(':')
            .filter(|d| !d.is_empty())
            .map(str::to_lowercase)
            .collect();
        dirs
    }

    pub fn applications(&self) -> &[PathBuf] {
        &self.applications
    }

    /// The file of the application `id`; a part of the id before a hyphen may be a folder (`kde-foo.desktop`).
    pub fn find(&self, id: &str) -> Option<PathBuf> {
        let inside = id.replacen('-', "/", 1);
        self.applications
            .iter()
            .flat_map(|dir| [dir.join(id), dir.join(&inside)])
            .find(|path| path.is_file())
    }

    fn list_names(&self) -> impl Iterator<Item = String> + '_ {
        let own = self.desktops.iter().map(|desktop| format!("{desktop}-{LIST_NAME}"));
        own.chain([LIST_NAME.to_owned()])
    }

    fn lists(&self) -> Vec<String> {
        let folders = self.config.iter().chain(&self.applications);
        folders
            .flat_map(|dir| self.list_names().map(|name| dir.join(name)))
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .collect()
    }

    /// The application that opens files of `mime`: the chosen one, else one added for the type, else one that declares
    /// it; failing these, the one of the type this one is a kind of.
    pub fn default_for(&self, mime: &str) -> Option<String> {
        let lists = self.lists();
        let caches: Vec<String> = self
            .applications
            .iter()
            .filter_map(|dir| std::fs::read_to_string(dir.join(CACHE_NAME)).ok())
            .collect();
        let mut kinds = lineage(mime);
        if !kinds.iter().any(|kind| kind == mime) {
            kinds.insert(0, mime.to_owned());
        }
        kinds.iter().find_map(|kind| {
            let removed = ids_in(&lists, REMOVED, kind);
            let chosen = ids_in(&lists, DEFAULTS, kind).into_iter();
            let offered = ids_in(&lists, ADDED, kind)
                .into_iter()
                .chain(ids_in(&caches, CACHED, kind));
            chosen
                .chain(offered.filter(|id| !removed.contains(id)))
                .find(|id| self.find(id).is_some())
        })
    }

    /// The applications the user added to `mime` and those taken from it.
    pub fn changes_for(&self, mime: &str) -> (Vec<String>, Vec<String>) {
        let lists = self.lists();
        (ids_in(&lists, ADDED, mime), ids_in(&lists, REMOVED, mime))
    }

    /// Makes `id` the default application of `mime` for the user. A list of the desktop goes before the general one,
    /// so where it has the type it is changed as well.
    pub fn set_default(&self, mime: &str, id: &str) -> Result<(), DefaultAppError> {
        let dir = self.config.first().ok_or(DefaultAppError::NoConfigDir)?;
        std::fs::create_dir_all(dir).map_err(|source| DefaultAppError::CreateDir {
            path: dir.clone(),
            source,
        })?;
        for name in self.list_names() {
            let path = dir.join(&name);
            let existing = existing_list(&path)?;
            let known = !ids_of(&existing, DEFAULTS, mime).is_empty();
            if known || name == LIST_NAME {
                write_list(&path, &upsert_default_app(&existing, mime, id))?;
            }
        }
        Ok(())
    }
}

/// Empty when there is none; one that cannot be read must not be taken for that, or it would be written over.
fn existing_list(path: &Path) -> Result<String, DefaultAppError> {
    match std::fs::read_to_string(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(DefaultAppError::Read {
            path: path.to_path_buf(),
            source,
        }),
        read => Ok(read.unwrap_or_default()),
    }
}

fn write_list(path: &Path, text: &str) -> Result<(), DefaultAppError> {
    // a list kept elsewhere behind a link stays there
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    crate::fs_atomic::write_atomic(&target, text.as_bytes()).map_err(|source| DefaultAppError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn ids_in(files: &[String], section: &str, mime: &str) -> Vec<String> {
    files.iter().flat_map(|text| ids_of(text, section, mime)).collect()
}

fn is_header(line: &str) -> bool {
    line.starts_with('[') && line.ends_with(']')
}

/// The applications of the line `mime=a.desktop;b.desktop;` under `section`.
fn ids_of(text: &str, section: &str, mime: &str) -> Vec<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if is_header(line) {
            inside = line == section;
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == mime
        {
            let ids = value.split(';').map(str::trim).filter(|id| !id.is_empty());
            return ids.map(str::to_owned).collect();
        }
    }
    Vec::new()
}

/// Insert/replace `mime=id` under `[Default Applications]`, leaving every other
/// line of the file untouched. Appends the section if it doesn't exist.
fn upsert_default_app(content: &str, mime: &str, id: &str) -> String {
    let new_line = format!("{mime}={id}");
    let mut out: Vec<String> = Vec::new();
    let (mut in_section, mut seen_section, mut done) = (false, false, false);
    for line in content.lines() {
        if is_header(line.trim()) {
            if in_section && !done {
                out.push(new_line.clone());
                done = true;
            }
            in_section = line.trim() == DEFAULTS;
            seen_section |= in_section;
        } else if in_section && line.split_once('=').is_some_and(|(key, _)| key.trim() == mime) {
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
            out.push(DEFAULTS.to_owned());
        }
        out.push(new_line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Scene {
        root: PathBuf,
        dirs: AppDirs,
    }

    fn scene(name: &str) -> Scene {
        let root = crate::tests::fixture(name);
        let dirs = AppDirs {
            config: vec![root.join("home/config"), root.join("etc/xdg")],
            applications: vec![root.join("home/applications"), root.join("usr/applications")],
            desktops: vec!["x-cinnamon".to_owned()],
        };
        for dir in dirs.config.iter().chain(&dirs.applications) {
            fs::create_dir_all(dir).unwrap();
        }
        for id in ["edit", "view", "play", "ide"] {
            fs::write(root.join(format!("usr/applications/{id}.desktop")), "[Desktop Entry]\n").unwrap();
        }
        Scene { root, dirs }
    }

    impl Scene {
        fn write(&self, path: &str, text: &str) {
            fs::write(self.root.join(path), text).unwrap();
        }

        fn default(&self, mime: &str) -> Option<String> {
            self.dirs.default_for(mime)
        }
    }

    #[test]
    fn the_lists_are_asked_from_the_user_to_the_cache_of_the_system() {
        let s = scene("mime-apps-order");
        s.write(
            "usr/applications/mimeinfo.cache",
            "[MIME Cache]\nimage/x-none=gone.desktop;view.desktop;\n",
        );
        assert_eq!(s.default("image/x-none").as_deref(), Some("view.desktop"));
        s.write(
            "etc/xdg/mimeapps.list",
            "[Added Associations]\nimage/x-none=ide.desktop;\n",
        );
        assert_eq!(s.default("image/x-none").as_deref(), Some("ide.desktop"));
        s.write(
            "usr/applications/mimeapps.list",
            "[Default Applications]\nimage/x-none=play.desktop\n",
        );
        assert_eq!(s.default("image/x-none").as_deref(), Some("play.desktop"));
        s.write(
            "etc/xdg/x-cinnamon-mimeapps.list",
            "[Default Applications]\nimage/x-none=edit.desktop\n",
        );
        assert_eq!(s.default("image/x-none").as_deref(), Some("edit.desktop"));
        // one that is not installed is passed over
        s.write(
            "home/config/mimeapps.list",
            "[Default Applications]\nimage/x-none=gone.desktop;view.desktop;\n",
        );
        assert_eq!(s.default("image/x-none").as_deref(), Some("view.desktop"));
        assert_eq!(s.default("image/x-other"), None);
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn an_application_removed_from_a_type_is_not_offered_and_a_type_falls_back_to_its_kind() {
        let s = scene("mime-apps-removed");
        s.write(
            "usr/applications/mimeinfo.cache",
            "[MIME Cache]\ntext/x-odd=ide.desktop;\ntext/plain=edit.desktop;\n",
        );
        assert_eq!(s.default("text/x-odd").as_deref(), Some("ide.desktop"));
        s.write(
            "home/config/mimeapps.list",
            "[Removed Associations]\ntext/x-odd=ide.desktop;\n",
        );
        assert_eq!(s.default("text/x-odd").as_deref(), Some("edit.desktop"));
        assert_eq!(s.dirs.changes_for("text/x-odd").1, ["ide.desktop"]);
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn a_new_default_counts_also_when_the_desktop_has_a_list_of_its_own() {
        let s = scene("mime-apps-set");
        s.write(
            "home/config/x-cinnamon-mimeapps.list",
            "[Default Applications]\na/b=view.desktop\nc/d=play.desktop\n",
        );
        s.dirs.set_default("a/b", "edit.desktop").unwrap();
        assert_eq!(s.default("a/b").as_deref(), Some("edit.desktop"));
        assert_eq!(s.default("c/d").as_deref(), Some("play.desktop"));
        s.dirs.set_default("e/f", "ide.desktop").unwrap();
        assert_eq!(s.default("e/f").as_deref(), Some("ide.desktop"));
        let own = fs::read_to_string(s.root.join("home/config/x-cinnamon-mimeapps.list")).unwrap();
        assert!(!own.contains("e/f"), "{own}");
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn an_id_with_a_hyphen_may_stand_for_a_folder() {
        let s = scene("mime-apps-folder");
        fs::create_dir_all(s.root.join("usr/applications/kde")).unwrap();
        s.write("usr/applications/kde/foo-bar.desktop", "[Desktop Entry]\n");
        assert_eq!(
            s.dirs.find("kde-foo-bar.desktop"),
            Some(s.root.join("usr/applications/kde/foo-bar.desktop"))
        );
        fs::remove_dir_all(&s.root).unwrap();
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
    fn a_list_that_cannot_be_read_is_not_written_over() {
        let s = scene("mime-apps-unreadable");
        let list = s.root.join("home/config/mimeapps.list");
        let theirs = b"[Default Applications]\nimage/png=caf\xe9.desktop\n";
        fs::write(&list, theirs).unwrap();
        s.dirs.set_default("text/plain", "edit.desktop").unwrap_err();
        assert_eq!(fs::read(&list).unwrap(), theirs);
        fs::remove_dir_all(&s.root).unwrap();
    }
}
