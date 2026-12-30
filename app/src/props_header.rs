//! The top of the General tab of Properties: a large picture of the item with its name and kind (Nautilus), and
//! the free space of a folder's file system with a usage bar (Nemo, Nautilus).

use mykrut_core::{FileEntry, disk_space::DiskSpace};
use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Size},
    widgets::{column, label, muted, row, with_tooltip},
};

use crate::{
    format_util::{human_size, kind_text},
    i18n::{tr, trf},
    model::{FileManager, Msg},
};

pub const PICTURE_BUTTON: &str = "props-header-choose";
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

/// Padding, so that the picture in a button is not larger than without it.
const PICTURE_BUTTON_PAD: u32 = 4;

impl FileManager {
    /// The picture of the item; for a folder a button that chooses another one (Nemo, Nautilus).
    fn header_picture(&self, cx: &ViewCx, entry: &FileEntry) -> Element<Msg> {
        if !entry.is_dir() || crate::trash_view::contains(&entry.path) {
            return self.entry_picture(HEADER_KEY, entry, ICON, PICTURE);
        }
        let tip = tr("Choose a picture as the icon");
        let picture = self.entry_picture(HEADER_KEY, entry, ICON, PICTURE - 2 * PICTURE_BUTTON_PAD);
        let button = zelazo::widgets::button(cx, PICTURE_BUTTON, tip)
            .ghost()
            .icon_only(picture)
            .map_node(|mut node| {
                node.layout.padding = Edges::all(PICTURE_BUTTON_PAD as f32);
                node.layout.size = Size {
                    width: Dimension::Px(PICTURE as f32),
                    height: Dimension::Px(PICTURE as f32),
                };
                node
            })
            .on_press(Msg::PropsPicture);
        with_tooltip(cx, PICTURE_BUTTON, button, tip)
    }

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
            .child(self.header_picture(cx, entry));
        let name_key = format!("{HEADER_KEY}-name");
        let name = crate::props::shown_name(entry).to_owned();
        // a name without spaces has nowhere to break, so it is cut to one line and whole in the tooltip
        let name = with_tooltip(cx, &name_key, label(&name_key, name.clone()).ellipsis_middle(), name);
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
            .with_children([name, muted(&format!("{HEADER_KEY}-kind"), summary(entry))]);
        let rename = self.props_row().map(|_| {
            zelazo::widgets::button(cx, format!("{HEADER_KEY}-rename"), tr("Rename..."))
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
            crate::usage_bar::usage_strip(&format!("{FREE_LINE}-usage"), disk),
        ],
    )
}
