//! The top of the General tab of Properties: a large picture of the item with its name and kind (Nautilus), and
//! the free space of a folder's file system with a usage bar (Nemo, Nautilus).

use mykrut_core::{FileEntry, disk_space::DiskSpace};
use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, FlexDirection, LayoutStyle, Size},
    widgets::{column, label, muted, progress_bar, row},
};

use crate::{
    format_util::{human_size, kind_text},
    i18n::{tr, trf},
    model::{FileManager, Msg},
};

pub const HEADER_KEY: &str = "props-header";
/// The free space line, whose value golden trees mask (it is the disk of whoever runs the tests).
pub const FREE_LINE: &str = "prop-free";
/// Side of the square the picture is fitted into; icons are drawn a little smaller, as in the grid.
const PICTURE: u32 = 64;
const ICON: u32 = 48;

/// "Folder", or the file's kind and size.
fn summary(entry: &FileEntry) -> String {
    let kind = kind_text(entry.mime, entry.is_dir());
    if entry.is_dir() {
        kind
    } else {
        format!("{kind}, {}", human_size(entry.size))
    }
}

fn used_fraction(disk: DiskSpace) -> f32 {
    if disk.total == 0 {
        return 0.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "a fraction for a bar")]
    let fraction = 1.0 - disk.free as f32 / disk.total as f32;
    fraction.clamp(0.0, 1.0)
}

impl FileManager {
    pub(crate) fn props_header(&self, cx: &ViewCx, entry: &FileEntry) -> Element<Msg> {
        let frame = Element::container(format!("{HEADER_KEY}-picture"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(PICTURE as f32),
                    height: Dimension::Px(PICTURE as f32),
                },
                justify: zelazo::ir::Justify::Center,
                align_items: Align::Center,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(self.entry_picture(HEADER_KEY, entry, ICON, PICTURE));
        let text = Element::container(format!("{HEADER_KEY}-text"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                justify: zelazo::ir::Justify::Center,
                grow: 1.0,
                basis: Dimension::Px(0.0),
                min_size: Size {
                    width: Dimension::Px(0.0),
                    height: Dimension::Auto,
                },
                gap: cx.space(Space::Xs),
                ..LayoutStyle::default()
            })
            .with_children([
                label(&format!("{HEADER_KEY}-name"), entry.name().to_owned()),
                muted(&format!("{HEADER_KEY}-kind"), summary(entry)),
            ]);
        let rename = self.props_row().map(|_| {
            zelazo::widgets::button(cx, &format!("{HEADER_KEY}-rename"), tr("Rename..."))
                .ghost()
                .on_press(Msg::PropsRename)
        });
        row(cx, HEADER_KEY, Space::Md, [frame, text].into_iter().chain(rename))
    }
}

/// "12.3 GB free of 500.0 GB" over a bar of the used part.
pub fn free_space(cx: &ViewCx, disk: DiskSpace) -> Element<Msg> {
    let text = trf(
        "{free} free of {total}",
        &[("free", &human_size(disk.free)), ("total", &human_size(disk.total))],
    );
    column(
        cx,
        &format!("{FREE_LINE}-box"),
        Space::Xs,
        [
            crate::props_view::line(cx, FREE_LINE, tr("Free space"), &text),
            progress_bar(&format!("{FREE_LINE}-usage"), tr("Used space"), used_fraction(disk)),
        ],
    )
}

#[cfg(test)]
mod tests {
    use mykrut_core::disk_space::DiskSpace;

    #[test]
    fn the_used_fraction_is_what_is_not_free() {
        assert!((super::used_fraction(DiskSpace { free: 25, total: 100 }) - 0.75).abs() < 1e-6);
        assert!(super::used_fraction(DiskSpace { free: 0, total: 0 }).abs() < 1e-6);
    }
}
