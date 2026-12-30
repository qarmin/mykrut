use std::{
    cell::Cell,
    collections::HashMap,
    path::Path,
    sync::{
        LazyLock, Mutex, OnceLock, PoisonError,
        atomic::{AtomicU8, Ordering},
    },
};

use mykrut_core::{
    FileEntry, FileType, icon_for_entry,
    icon_theme::{IconFormat, IconThemes},
    theme_names::{MimeIcons, names_for_logical},
};
use zelazo::{
    app::Element,
    ir::{Dimension, Edges, LayoutStyle, Position, Size, Style, Token, tokens::color},
    raster::SharedAssets,
    svg::{SvgAssets, SvgFiles, SvgSource},
};

use crate::{folder_color::FolderColor, icon_files::FILES, thumbs::Ready};

/// How file type icons are drawn; stored in the settings as its index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconStyle {
    #[default]
    Colored,
    Mono,
    /// The desktop's icon theme (freedesktop icon theme specification), bundled colored icons where it has none.
    System,
}

impl IconStyle {
    pub const ALL: [Self; 3] = [Self::Colored, Self::Mono, Self::System];

    pub fn from_setting(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn setting(self) -> u8 {
        self as u8
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Colored => crate::i18n::tr("Colored"),
            Self::Mono => crate::i18n::tr("Monochrome"),
            Self::System => crate::i18n::tr("System theme"),
        }
    }
}

static STYLE: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static THREAD_STYLE: Cell<Option<IconStyle>> = const { Cell::new(None) };
    /// Views are built on the UI thread only, which also sets it.
    static FOLDERS: Cell<Option<FolderColor>> = const { Cell::new(None) };
}

/// Presentation setting shared by every icon call site (file rows, grid cells, sidebar). The UI thread keeps its own
/// copy so harness tests running side by side cannot change each other's icons between two view builds.
pub fn set_style(style: IconStyle) {
    THREAD_STYLE.with(|cell| cell.set(Some(style)));
    if !cfg!(test) {
        STYLE.store(style.setting(), Ordering::Relaxed);
    }
    if style == IconStyle::System {
        std::thread::spawn(|| {
            system();
        });
    }
}

pub fn style() -> IconStyle {
    THREAD_STYLE
        .with(Cell::get)
        .unwrap_or_else(|| IconStyle::from_setting(STYLE.load(Ordering::Relaxed)))
}

/// The color the bundled folder icons are painted with, given by the style of the window.
pub fn set_folder_color(color: Option<FolderColor>) {
    FOLDERS.with(|cell| cell.set(color));
}

fn is_folder(name: &str) -> bool {
    name.strip_prefix(PLAIN_FOLDER)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

/// Bundled icons and system theme icons found so far, shared by every window and harness of the process.
static SVG_FILES: LazyLock<SvgFiles> = LazyLock::new(|| {
    let files = SvgAssets::new().files();
    for (name, data) in FILES {
        files.add_lazily(*name, *data);
    }
    files
});

/// A file type icon in the style chosen in the settings.
pub fn themed<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    match style() {
        IconStyle::Colored => colored(key, name, size),
        IconStyle::Mono => mono(key, name, size),
        IconStyle::System => match system().logical(name) {
            Some(file) => from_file(key, &file, size),
            None => colored(key, name, size),
        },
    }
}

pub type Assets = SharedAssets<SvgAssets<SharedAssets>>;

pub fn assets(shared: SharedAssets) -> Assets {
    shared.or(SvgAssets::from(SVG_FILES.clone()).or(PNG_ICONS.clone()))
}

/// Size the theme is asked for; SVG files are drawn at whatever size the view shows them.
const SYSTEM_LOOKUP_PX: u32 = 64;
const SYSTEM_FORMATS: &[IconFormat] = &[IconFormat::Svg, IconFormat::Png];
const PLAIN_FOLDER: &str = "folder";
const SYSTEM_PREFIX: &str = "s-";

/// PNG icons of the system theme found so far (SVG ones go to [`SVG_FILES`]), shared like those.
static PNG_ICONS: LazyLock<SharedAssets> = LazyLock::new(SharedAssets::new);

/// A theme file stored for drawing, by the source an image node names it with.
#[derive(Clone, Debug)]
enum ThemeIcon {
    Svg(String),
    Png(String),
}

/// The system theme and, per icon asked for, its stored file (`None`: the theme has no usable file for it).
struct SystemIcons {
    themes: IconThemes,
    mime: MimeIcons,
    found: Mutex<HashMap<String, Option<ThemeIcon>>>,
}

static SYSTEM: OnceLock<SystemIcons> = OnceLock::new();

fn system() -> &'static SystemIcons {
    SYSTEM.get_or_init(|| {
        let started = std::time::Instant::now();
        let icons = SystemIcons {
            themes: IconThemes::system(),
            mime: MimeIcons::system(),
            found: Mutex::default(),
        };
        tracing::info!(
            themes = ?icons.themes.theme_names().collect::<Vec<_>>(),
            ms = started.elapsed().as_millis(),
            "system icon theme indexed"
        );
        icons
    })
}

impl SystemIcons {
    fn cached(&self, cache_key: &str) -> Option<Option<ThemeIcon>> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(cache_key)
            .cloned()
    }

    fn resolve(&self, cache_key: &str, names: impl FnOnce() -> Vec<String>) -> Option<ThemeIcon> {
        if let Some(found) = self.cached(cache_key) {
            return found;
        }
        let names = names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let file = self
            .themes
            .lookup(&names, SYSTEM_LOOKUP_PX, 1, SYSTEM_FORMATS)
            .and_then(|file| store(&file.path, file.format));
        self.remember(cache_key, file)
    }

    fn remember(&self, cache_key: &str, file: Option<ThemeIcon>) -> Option<ThemeIcon> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(cache_key.to_owned(), file.clone());
        file
    }

    fn logical(&self, logical: &str) -> Option<ThemeIcon> {
        self.resolve(logical, || {
            names_for_logical(logical).iter().map(|s| (*s).to_owned()).collect()
        })
    }

    fn colored_folder(&self, logical: &str, color: FolderColor) -> Option<ThemeIcon> {
        self.resolve(&format!("{logical}-{}", color.id()), || {
            let kind = logical.strip_prefix(PLAIN_FOLDER).unwrap_or_default();
            vec![
                format!("{PLAIN_FOLDER}-{}{kind}", color.id()),
                format!("{PLAIN_FOLDER}-{}", color.id()),
            ]
        })
    }

    fn entry(&self, entry: &FileEntry) -> Option<ThemeIcon> {
        if entry.file_type == FileType::Directory {
            return self.logical(icon_for_entry(entry));
        }
        let mime = entry.mime.unwrap_or_default();
        self.resolve(&format!("mime:{mime}"), || self.mime.names_for_entry(entry))
    }
}

/// Reads a theme file into the shared assets once, by its path.
fn store(path: &Path, format: IconFormat) -> Option<ThemeIcon> {
    let name = format!("{SYSTEM_PREFIX}{}", path.display());
    match format {
        IconFormat::Svg => {
            if !SVG_FILES.contains(&name) {
                SVG_FILES.add_lazily_if_missing(name.clone(), std::fs::read(path).ok()?);
            }
            Some(ThemeIcon::Svg(name))
        }
        IconFormat::Png => {
            let source = match PNG_ICONS.source(&name) {
                Some(source) => source,
                None => PNG_ICONS.replace_png(&name, std::fs::read(path).ok()?).ok()?,
            };
            Some(ThemeIcon::Png(source))
        }
    }
}

const APP_PREFIX: &str = "app:";
const SYMBOLIC_SUFFIX: &str = "-symbolic.svg";
/// Drawn for an application whose icon is not found (yet).
const APP_FALLBACK: &str = "executable";

/// Finds the icons of applications (`Icon=` of their desktop files: theme names or absolute paths) so that [`app`]
/// draws them; blocking (indexes the icon theme on first use, reads files), so call it off the UI thread.
pub fn find_app_icons(icons: &[String]) {
    let system = system();
    for icon in icons {
        let key = format!("{APP_PREFIX}{icon}");
        let path = Path::new(icon);
        if path.is_absolute() {
            if system.cached(&key).is_none() {
                let format = match path.extension().and_then(|e| e.to_str()) {
                    Some(ext) if ext.eq_ignore_ascii_case("svg") => Some(IconFormat::Svg),
                    Some(ext) if ext.eq_ignore_ascii_case("png") => Some(IconFormat::Png),
                    _ => None,
                };
                let file = format.and_then(|f| store(path, f));
                system.remember(&key, file);
            }
        } else {
            system.resolve(&key, || vec![icon.clone()]);
        }
    }
}

/// The icon of an application, once [`find_app_icons`] found it; a generic one until then or when there is none.
pub fn app<Msg>(key: impl Into<String>, icon: Option<&str>, size: u32) -> Element<Msg> {
    let found = icon.and_then(|icon| SYSTEM.get()?.cached(&format!("{APP_PREFIX}{icon}")).flatten());
    match found {
        Some(file) => from_file(key, &file, size),
        None => colored(key, APP_FALLBACK, size),
    }
}

/// What a menu entry names the icon of an application or an action with; the generic one until it is found.
pub fn app_source(icon: Option<&str>, size: u32) -> String {
    let found = icon.and_then(|icon| SYSTEM.get()?.cached(&format!("{APP_PREFIX}{icon}")).flatten());
    match found {
        // drawn by the theme's makers to take the color of the text
        Some(ThemeIcon::Svg(name)) if name.ends_with(SYMBOLIC_SUFFIX) => SvgSource::new(name, size, size).to_string(),
        Some(file) => source_of(&file, size),
        None => colored_source(APP_FALLBACK, size),
    }
}

fn source_of(file: &ThemeIcon, size: u32) -> String {
    match file {
        ThemeIcon::Svg(name) => SvgSource::new(name, size, size).colors().to_string(),
        ThemeIcon::Png(source) => source.clone(),
    }
}

fn from_file<Msg>(key: impl Into<String>, file: &ThemeIcon, size: u32) -> Element<Msg> {
    Element::image(key.into(), source_of(file, size)).layout(fixed_square(size))
}

fn fixed_square(size: u32) -> LayoutStyle {
    let px = Dimension::Px(size as f32);
    LayoutStyle {
        size: Size { width: px, height: px },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

/// What the user gave a folder in place of its usual icon; a picture goes before a color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look<'a> {
    pub color: Option<FolderColor>,
    pub picture: Option<&'a Ready>,
}

/// A folder's icon by its bundled `name`, or the picture or color given to the folder. For a color: the icon theme's
/// own colored folder (as in Mint's and Papirus' themes) when the system style is on and has one, else the bundled icon
/// painted over.
pub fn folder<Msg>(key: impl Into<String>, name: &str, look: Look<'_>, size: u32) -> Element<Msg> {
    if let Some(picture) = look.picture {
        return crate::thumb_art::squared(&key.into(), picture, size, Marks::default());
    }
    let Some(color) = look.color else {
        return themed(key, name, size);
    };
    if style() == IconStyle::System
        && let Some(file) = system().colored_folder(name, color)
    {
        return from_file(key, &file, size);
    }
    Element::image(key.into(), painted_source(name, color, size)).layout(fixed_square(size))
}

/// What an image node names a bundled folder icon in a color with; paints the icon on first use.
pub fn painted_source(name: &str, color: FolderColor, size: u32) -> String {
    let painted = format!("c-{name}-{}", color.id());
    if !SVG_FILES.contains(&painted) {
        let plain = format!("c-{name}");
        let svg = FILES
            .iter()
            .find(|(bundled, _)| *bundled == plain)
            .and_then(|(_, svg)| std::str::from_utf8(svg).ok())
            .unwrap_or_default();
        SVG_FILES.add_lazily_if_missing(painted.clone(), color.paint(svg).into_bytes());
    }
    SvgSource::new(painted, size, size).colors().to_string()
}

/// What an image node names a full-color bundled icon with.
pub fn colored_source(name: &str, size: u32) -> String {
    if let Some(color) = FOLDERS.with(Cell::get)
        && is_folder(name)
    {
        return painted_source(name, color, size);
    }
    SvgSource::new(format!("c-{name}"), size, size).colors().to_string()
}

/// The emblem of a starred item, also the icon of the Starred place.
const STARRED_EMBLEM: &str = "starred";

/// The emblem of an item pinned to the top of its folder.
const PINNED_EMBLEM: &str = "pinned";

/// What an image node names a monochrome icon with; it is drawn in the foreground of the node.
pub fn mono_source(name: &str, size: u32) -> String {
    SvgSource::new(format!("m-{name}"), size, size).to_string()
}

/// A monochrome toolbar icon, tinted with the text color.
pub fn mono<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    let source = mono_source(name, size);
    // images do not inherit the text color (zelazo draws them white without one of their own)
    Element::image(key.into(), source)
        .layout(fixed_square(size))
        .style(Style {
            foreground: Some(Token::new(color::ON_SURFACE)),
            ..Style::default()
        })
}

/// A full-color icon for a file type or special folder.
pub fn colored<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    Element::image(key.into(), colored_source(name, size)).layout(fixed_square(size))
}

const MIN_EMBLEM: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
}

fn emblem<Msg>(key: String, name: &str, side: u32, corner: Corner) -> Element<Msg> {
    let (top, left) = (corner != Corner::BottomRight, corner == Corner::TopLeft);
    themed(key, name, side).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(side as f32),
            height: Dimension::Px(side as f32),
        },
        position: Position::Absolute,
        inset: Edges {
            top: top.then_some(0.0),
            right: (!left).then_some(0.0),
            bottom: (!top).then_some(0.0),
            left: left.then_some(0.0),
        },
        ..LayoutStyle::default()
    })
}

/// The star of a starred item over a picture `art` px wide (a thumbnail), top right.
pub fn star_over<Msg>(key: impl Into<String>, art: u32) -> Element<Msg> {
    emblem(key.into(), STARRED_EMBLEM, (art / 4).max(MIN_EMBLEM), Corner::TopRight)
}

/// The pin of a pinned item over a picture, top left.
pub fn pin_over<Msg>(key: impl Into<String>, art: u32) -> Element<Msg> {
    emblem(key.into(), PINNED_EMBLEM, (art / 4).max(MIN_EMBLEM), Corner::TopLeft)
}

/// What the user marked an item with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks<'a> {
    pub starred: bool,
    pub pinned: bool,
    pub look: Look<'a>,
}

/// The icon of `entry`, with the look given to it (folders only), with emblems: an arrow for a symbolic link (bottom
/// right), a star for a starred item (top right), a pin for a pinned one (top left).
pub fn for_entry<Msg>(key: impl Into<String>, entry: &FileEntry, size: u32, marks: Marks<'_>) -> Element<Msg> {
    let key = key.into();
    let Marks { starred, pinned, look } = marks;
    let icon = match style() {
        _ if entry.is_dir() && look != Look::default() => folder(key.clone(), icon_for_entry(entry), look, size),
        IconStyle::System => match system().entry(entry) {
            Some(file) => from_file(key.clone(), &file, size),
            None => colored(key.clone(), icon_for_entry(entry), size),
        },
        _ => themed(key.clone(), icon_for_entry(entry), size),
    };
    if !entry.is_symlink && !starred && !pinned {
        return icon;
    }
    let badge = (size / 2).max(MIN_EMBLEM);
    let mut children = vec![icon];
    if entry.is_symlink {
        children.push(emblem(
            format!("{key}-link"),
            "symlink-emblem",
            badge,
            Corner::BottomRight,
        ));
    }
    if starred {
        children.push(emblem(format!("{key}-star"), STARRED_EMBLEM, badge, Corner::TopRight));
    }
    if pinned {
        children.push(emblem(format!("{key}-pin"), PINNED_EMBLEM, badge, Corner::TopLeft));
    }
    Element::container(format!("{key}-linkbox"))
        .layout(fixed_square(size))
        .with_children(children)
}

#[cfg(test)]
mod tests {
    use super::{APP_PREFIX, SYSTEM, ThemeIcon, find_app_icons};

    #[test]
    fn an_application_icon_given_as_a_path_is_found_and_a_missing_one_remembered_as_none() {
        let dir = crate::tests::test_root().join(format!("mykrut-app-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = dir.join("tool.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>"#,
        )
        .unwrap();
        let svg = svg.display().to_string();
        let missing = dir.join("missing.png").display().to_string();
        find_app_icons(&[svg.clone(), missing.clone()]);
        let system = SYSTEM.get().unwrap();
        assert!(matches!(
            system.cached(&format!("{APP_PREFIX}{svg}")),
            Some(Some(ThemeIcon::Svg(_)))
        ));
        assert!(matches!(system.cached(&format!("{APP_PREFIX}{missing}")), Some(None)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
