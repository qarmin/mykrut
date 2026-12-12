use std::sync::atomic::{AtomicBool, Ordering};

use mykrut_core::{FileEntry, icon_for_entry};
use zelazo_app::Element;
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size};
use zelazo_raster_cpu::SharedAssets;
use zelazo_svg::{SvgAssets, SvgSource};

use crate::icon_files::FILES;

static MONO: AtomicBool = AtomicBool::new(false);

/// Presentation setting shared by every icon call site (file rows, grid cells, sidebar).
pub fn set_mono(mono: bool) {
    MONO.store(mono, Ordering::Relaxed);
}

/// A file type icon in the style chosen in the settings.
pub fn themed<Msg>(key: impl Into<String>, name: &str, size: u32) -> Element<Msg> {
    if MONO.load(Ordering::Relaxed) {
        mono(key, name, size)
    } else {
        colored(key, name, size)
    }
}

pub type Assets = SharedAssets<SvgAssets>;

pub fn assets(shared: SharedAssets) -> Assets {
    let mut svg = SvgAssets::new();
    for (name, data) in FILES {
        svg.add_lazily(*name, data);
    }
    shared.or(svg)
}

fn fixed_square(size: u32) -> LayoutStyle {
    let px = Dimension::Px(size as f32);
    LayoutStyle {
        size: Size { width: px, height: px },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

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

pub fn for_entry<Msg>(key: impl Into<String>, entry: &FileEntry, size: u32) -> Element<Msg> {
    let key = key.into();
    let icon = themed(key.clone(), icon_for_entry(entry), size);
    if !entry.is_symlink {
        return icon;
    }
    let badge = (size / 2).max(8);
    let emblem = themed(format!("{key}-link"), "symlink-emblem", badge).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(badge as f32),
            height: Dimension::Px(badge as f32),
        },
        position: Position::Absolute,
        inset: Edges {
            top: None,
            right: Some(0.0),
            bottom: Some(0.0),
            left: None,
        },
        ..LayoutStyle::default()
    });
    Element::container(format!("{key}-linkbox"))
        .layout(fixed_square(size))
        .with_children([icon, emblem])
}
