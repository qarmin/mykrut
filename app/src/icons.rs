use std::{
    collections::HashMap,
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
    ir::{Dimension, Edges, LayoutStyle, Position, Size},
    raster::SharedAssets,
    svg::{SvgAssets, SvgFiles, SvgSource},
};

use crate::icon_files::FILES;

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

/// Presentation setting shared by every icon call site (file rows, grid cells, sidebar).
pub fn set_style(style: IconStyle) {
    STYLE.store(style.setting(), Ordering::Relaxed);
    if style == IconStyle::System {
        std::thread::spawn(|| {
            system();
        });
    }
}

pub fn style() -> IconStyle {
    IconStyle::from_setting(STYLE.load(Ordering::Relaxed))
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

fn system() -> &'static SystemIcons {
    static SYSTEM: OnceLock<SystemIcons> = OnceLock::new();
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
    fn resolve(&self, cache_key: &str, names: impl FnOnce() -> Vec<String>) -> Option<ThemeIcon> {
        if let Some(found) = self.found.lock().unwrap_or_else(PoisonError::into_inner).get(cache_key) {
            return found.clone();
        }
        let names = names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let file = self
            .themes
            .lookup(&names, SYSTEM_LOOKUP_PX, 1, SYSTEM_FORMATS)
            .and_then(|file| {
                let name = format!("{SYSTEM_PREFIX}{}", file.path.display());
                match file.format {
                    IconFormat::Svg => {
                        if !SVG_FILES.contains(&name) {
                            SVG_FILES.add_lazily_if_missing(name.clone(), std::fs::read(&file.path).ok()?);
                        }
                        Some(ThemeIcon::Svg(name))
                    }
                    IconFormat::Png => {
                        let source = match PNG_ICONS.source(&name) {
                            Some(source) => source,
                            None => PNG_ICONS.replace_png(&name, std::fs::read(&file.path).ok()?).ok()?,
                        };
                        Some(ThemeIcon::Png(source))
                    }
                }
            });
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

    fn entry(&self, entry: &FileEntry) -> Option<ThemeIcon> {
        if entry.file_type == FileType::Directory {
            return self.logical(icon_for_entry(entry));
        }
        let mime = entry.mime.unwrap_or_default();
        self.resolve(&format!("mime:{mime}"), || self.mime.names_for_entry(entry))
    }
}

fn from_file<Msg>(key: impl Into<String>, file: &ThemeIcon, size: u32) -> Element<Msg> {
    let source = match file {
        ThemeIcon::Svg(name) => SvgSource::new(name, size, size).colors().to_string(),
        ThemeIcon::Png(source) => source.clone(),
    };
    Element::image(key.into(), source).layout(fixed_square(size))
}

fn fixed_square(size: u32) -> LayoutStyle {
    let px = Dimension::Px(size as f32);
    LayoutStyle {
        size: Size { width: px, height: px },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

/// The emblem of a starred item, also the icon of the Starred place.
const STARRED_EMBLEM: &str = "starred";

/// A monochrome toolbar icon, tinted with the text color.
pub fn mono<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    let source = SvgSource::new(format!("m-{name}"), size, size).to_string();
    Element::image(key.into(), source).layout(fixed_square(size))
}

/// A full-color icon for a file type or special folder.
pub fn colored<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    let source = SvgSource::new(format!("c-{name}"), size, size).colors().to_string();
    Element::image(key.into(), source).layout(fixed_square(size))
}

const MIN_EMBLEM: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopRight,
    BottomRight,
}

fn emblem<Msg>(key: String, name: &str, side: u32, corner: Corner) -> Element<Msg> {
    let top = corner == Corner::TopRight;
    themed(key, name, side).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(side as f32),
            height: Dimension::Px(side as f32),
        },
        position: Position::Absolute,
        inset: Edges {
            top: top.then_some(0.0),
            right: Some(0.0),
            bottom: (!top).then_some(0.0),
            left: None,
        },
        ..LayoutStyle::default()
    })
}

/// The star of a starred item over a picture `art` px wide (a thumbnail), top right.
pub fn star_over<Msg>(key: impl Into<String>, art: u32) -> Element<Msg> {
    emblem(key.into(), STARRED_EMBLEM, (art / 4).max(MIN_EMBLEM), Corner::TopRight)
}

/// The icon of `entry` with emblems: an arrow for a symbolic link (bottom right), a star for a starred item (top right).
pub fn for_entry<Msg>(key: impl Into<String>, entry: &FileEntry, size: u32, starred: bool) -> Element<Msg> {
    let key = key.into();
    let icon = match style() {
        IconStyle::System => match system().entry(entry) {
            Some(file) => from_file(key.clone(), &file, size),
            None => colored(key.clone(), icon_for_entry(entry), size),
        },
        _ => themed(key.clone(), icon_for_entry(entry), size),
    };
    if !entry.is_symlink && !starred {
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
    Element::container(format!("{key}-linkbox"))
        .layout(fixed_square(size))
        .with_children(children)
}
