//! How full a disk is: a strip that changes color as the space runs out, and a caption in numbers.

use mykrut_core::disk_space::DiskSpace;
use zelazo::{
    app::Element,
    ir::{
        Dimension, Edges, FlexDirection, LayoutStyle, Position, Style, Token,
        tokens::{color, typography},
    },
    widgets::progress_bar,
};

use crate::{format_util::human_size, i18n::tr, model::Msg};

const GETTING_FULL: f32 = 0.75;
const ALMOST_FULL: f32 = 0.9;
const STRIP_HEIGHT: f32 = 4.0;
const CAPTION_GAP: f32 = 2.0;
/// Room for the strip and its caption below the name of a sidebar entry.
const BELOW_NAME: f32 = 24.0;
const BOTTOM: f32 = 5.0;
/// Where the names of the sidebar entries start: the padding of the button, its icon and the gap after it.
const NAME_LEFT: f32 = 38.0;
const NAME_RIGHT: f32 = 10.0;

pub fn used_fraction(disk: DiskSpace) -> f32 {
    if disk.total == 0 {
        return 0.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "a fraction for a bar")]
    let fraction = 1.0 - disk.free as f32 / disk.total as f32;
    fraction.clamp(0.0, 1.0)
}

fn fill_color(used: f32) -> &'static str {
    if used > ALMOST_FULL {
        color::DANGER
    } else if used > GETTING_FULL {
        color::WARNING
    } else {
        color::ACCENT
    }
}

/// "6.40 / 16.0 GB", the unit once when both sides share it.
fn used_of_total(disk: DiskSpace) -> String {
    let used = human_size(disk.total.saturating_sub(disk.free));
    let total = human_size(disk.total);
    let unit = |text: &str| text.rsplit_once(' ').map(|(_, unit)| unit.to_owned());
    let used = match used.rsplit_once(' ') {
        Some((number, own)) if unit(&total).as_deref() == Some(own) => number.to_owned(),
        _ => used,
    };
    format!("{used} / {total}")
}

/// Whether the strip and the caption of both show the same: the free space of a disk in use changes all the time.
pub fn shows_the_same(a: Option<DiskSpace>, b: Option<DiskSpace>) -> bool {
    a.map(used_of_total) == b.map(used_of_total)
}

pub fn usage_strip(key: &str, disk: DiskSpace) -> Element<Msg> {
    let used = used_fraction(disk);
    progress_bar(key, tr("Used space"), used).map_node(|mut node| {
        node.layout.size.height = Dimension::Px(STRIP_HEIGHT);
        // the fill of a chosen entry is the default track color
        node.style.fill = Some(Token::new(color::BORDER));
        for fill in &mut node.children {
            fill.style.fill = Some(Token::new(fill_color(used)));
        }
        node
    })
}

/// A sidebar entry with the strip and the caption under its name, inside the entry: they light and click with it.
pub fn with_usage(entry: Element<Msg>, key: &str, disk: DiskSpace) -> Element<Msg> {
    let caption = Element::text(format!("{key}-text"), used_of_total(disk))
        .ellipsis()
        .style(Style {
            foreground: Some(Token::new(color::ON_SURFACE_MUTED)),
            typography: Some(Token::new(typography::CAPTION)),
            ..Style::default()
        });
    let below = Element::container(format!("{key}-box"))
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: None,
                left: Some(NAME_LEFT),
                right: Some(NAME_RIGHT),
                bottom: Some(BOTTOM),
            },
            direction: FlexDirection::Column,
            gap: CAPTION_GAP,
            ..LayoutStyle::default()
        })
        .with_children([usage_strip(key, disk), caption]);
    entry
        .map_node(|mut node| {
            node.layout.padding.bottom += BELOW_NAME;
            node
        })
        .child(below)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    #[test]
    fn the_used_fraction_is_what_is_not_free() {
        assert!((used_fraction(DiskSpace { free: 25, total: 100 }) - 0.75).abs() < 1e-6);
        assert!(used_fraction(DiskSpace { free: 0, total: 0 }).abs() < 1e-6);
    }

    #[test]
    fn the_strip_warns_above_three_quarters_and_alarms_above_nine_tenths() {
        assert_eq!(fill_color(0.75), color::ACCENT);
        assert_eq!(fill_color(0.76), color::WARNING);
        assert_eq!(fill_color(0.9), color::WARNING);
        assert_eq!(fill_color(0.91), color::DANGER);
    }

    #[test]
    fn a_shared_unit_is_written_once() {
        let disk = |free, total| used_of_total(DiskSpace { free, total });
        assert_eq!(disk(10 * GB, 16 * GB), "6.00 / 16.0 GB");
        assert_eq!(disk(16 * GB - GB / 2, 16 * GB), "512 MB / 16.0 GB");
    }
}
