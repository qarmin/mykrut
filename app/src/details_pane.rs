//! The details pane at the right of the files (cosmic-files "Show details", Dolphin's Information panel): a large
//! picture and the facts of the selected item, of the whole selection, or of the folder when nothing is selected.

use mykrut_core::{FileEntry, uid_map::format_user};
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Size, Style, Token, tokens::color},
    widgets::{button, heading, label, muted, row},
};

use crate::{
    columns::permissions_text,
    format_util::{human_size, kind_text},
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    tab::Tab,
};

pub const DETAILS_KEY: &str = "details";
const WIDTH: f32 = 240.0;
/// Side of the square the picture (thumbnail or icon) is fitted into.
const PICTURE: u32 = 160;
/// Icons are drawn smaller than a thumbnail, as in the grid.
const ICON: u32 = 96;
const NAME_WIDTH: f32 = 82.0;
const FOLDER_ICON: &str = "folder";
/// The fact naming the owner, which golden trees mask (it is whoever runs the tests).
pub const OWNER_FACT: &str = "details-owner";

/// Media rows (image size, duration, camera...) shown for one file, read off the UI thread.
const MAX_MEDIA_ROWS: usize = 5;

/// The media facts of the file the details pane shows, probed once per selected path.
#[derive(Default)]
pub struct DetailsMedia {
    path: Option<std::path::PathBuf>,
    rows: Vec<(String, String)>,
}

impl DetailsMedia {
    fn rows_for(&self, path: &std::path::Path) -> &[(String, String)] {
        if self.path.as_deref() == Some(path) {
            &self.rows
        } else {
            &[]
        }
    }

    pub(crate) fn has_rows(&self) -> bool {
        !self.rows.is_empty()
    }

    pub(crate) fn probed(&mut self, path: &std::path::Path, rows: Vec<(String, String)>) {
        if self.path.as_deref() == Some(path) {
            self.rows = rows;
        }
    }
}

/// The only selected entry; the cursor row is tried first so a big folder is not scanned on every frame.
pub fn single_selected(tab: &Tab) -> Option<&FileEntry> {
    let (path, _) = tab.selected.single()?;
    tab.cursor
        .and_then(|row| tab.entry(row))
        .filter(|e| &e.path == path)
        .or_else(|| tab.entries().find(|e| &e.path == path))
}

fn fact(cx: &ViewCx, key: &str, name: &str, value: String) -> Element<Msg> {
    let name_cell = Element::container(format!("{key}-namebox"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(NAME_WIDTH),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(muted(&format!("{key}-name"), name.to_owned()));
    let value_cell = label(&format!("{key}-value"), value).layout(LayoutStyle {
        grow: 1.0,
        basis: Dimension::Px(0.0),
        min_size: Size {
            width: Dimension::Px(0.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    });
    row(cx, key, Space::Sm, [name_cell, value_cell])
}

/// Long names without spaces would push the pane wider than its fixed width.
fn title(text: String) -> Element<Msg> {
    heading("details-title", text).ellipsis()
}

fn contents_text(folders: usize, files: usize) -> String {
    format!(
        "{}, {}",
        crate::tab::count_folders(folders),
        crate::tab::count_files(files)
    )
}

impl FileManager {
    pub(crate) fn details_pane(&self, cx: &ViewCx) -> Element<Msg> {
        let tab = self.tab();
        let mut items = Vec::new();
        match (single_selected(tab), tab.selected.len()) {
            (Some(entry), _) => self.single_details(cx, tab, entry, &mut items),
            (None, 0) => {
                items.push(picture_frame(icons::themed("details-icon", FOLDER_ICON, ICON)));
                items.push(title(tab.title()));
                let folders = tab.entries().filter(|e| e.is_dir()).count();
                let files = tab.len() - folders;
                let bytes: u64 = tab.entries().filter(|e| !e.is_dir()).map(|e| e.size).sum();
                items.push(fact(
                    cx,
                    "details-contents",
                    tr("Contents"),
                    contents_text(folders, files),
                ));
                items.push(fact(cx, "details-size", tr("Files size"), human_size(bytes)));
            }
            (None, count) => {
                items.push(title(crate::i18n::trn(
                    count as u64,
                    "{n} item selected",
                    "{n} items selected",
                    &[],
                )));
                let folders = tab.selected.folder_count();
                items.push(fact(
                    cx,
                    "details-contents",
                    tr("Contents"),
                    contents_text(folders, count - folders),
                ));
                items.push(fact(
                    cx,
                    "details-size",
                    tr("Files size"),
                    human_size(tab.selected.bytes()),
                ));
            }
        }
        Element::container(DETAILS_KEY)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Sm),
                padding: Edges::all(cx.space(Space::Md)),
                size: Size {
                    width: Dimension::Px(WIDTH),
                    height: Dimension::Percent(100.0),
                },
                shrink: 0.0,
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(color::SURFACE)),
                ..Style::default()
            })
            .with_children(items)
    }

    fn single_details(&self, cx: &ViewCx, tab: &Tab, entry: &FileEntry, items: &mut Vec<Element<Msg>>) {
        items.push(picture_frame(self.entry_picture("details", entry, ICON, PICTURE)));
        items.push(title(crate::format_util::display_name(entry.name()).into_owned()));
        items.push(fact(
            cx,
            "details-type",
            tr("Type"),
            kind_text(entry.mime, entry.is_dir()),
        ));
        let size = if entry.is_dir() {
            self.folder_size_text(entry)
        } else {
            human_size(entry.size)
        };
        items.push(fact(cx, "details-size", tr("Size"), size));
        items.push(fact(
            cx,
            "details-modified",
            tr("Modified"),
            self.behavior.date_format.text(entry.mtime),
        ));
        items.push(fact(
            cx,
            "details-permissions",
            tr("Permissions"),
            permissions_text(entry),
        ));
        items.push(fact(cx, OWNER_FACT, tr("Owner"), format_user(entry.permissions.uid)));
        for (i, (name, value)) in self.details_media.rows_for(&entry.path).iter().enumerate() {
            items.push(fact(cx, &format!("details-media-{i}"), name, value.clone()));
        }
        if let Some(parent) = entry.path.parent().filter(|p| *p != tab.current) {
            items.push(fact(
                cx,
                "details-location",
                tr("Location"),
                parent.display().to_string(),
            ));
        }
        items.push(row(
            cx,
            "details-actions",
            Space::Sm,
            [
                button(cx, "details-open", tr("Open")).on_press(Msg::OpenSelected),
                button(cx, "details-properties", tr("Properties"))
                    .secondary()
                    .on_press(Msg::ShowProperties),
            ],
        ));
    }

    /// The thumbnail of the single selected file, also in the list view where the grid asks for none.
    pub(crate) fn details_thumbnail(&mut self) -> Task<Msg> {
        if !self.show_details {
            return Task::none();
        }
        let Some(entry) = self.tabs.get(self.active).and_then(single_selected) else {
            return Task::none();
        };
        let thumb = self.thumbs.want(entry);
        if entry.is_dir() || self.details_media.path.as_ref() == Some(&entry.path) {
            return thumb;
        }
        let path = entry.path.clone();
        let mime = entry.mime;
        self.details_media = DetailsMedia {
            path: Some(path.clone()),
            rows: Vec::new(),
        };
        let probe = Task::run(move || {
            let media = mykrut_core::media_meta::probe(&path, mime);
            let rows = media
                .rows
                .into_iter()
                .take(MAX_MEDIA_ROWS)
                .map(|(key, value)| (crate::i18n::tr_owned(&key), value))
                .collect();
            Msg::DetailsMedia { path, rows }
        });
        Task::batch([thumb, probe])
    }

    /// The thumbnail of `entry` when one is ready, fitted into a `picture` square, else its icon at `icon` px; keys
    /// `{prefix}-thumb` / `{prefix}-icon`.
    pub(crate) fn entry_picture(&self, prefix: &str, entry: &FileEntry, icon: u32, picture: u32) -> Element<Msg> {
        let starred = self.starred.contains(&entry.path);
        let Some(ready) = self.thumbs.ready(&entry.path) else {
            return icons::for_entry(format!("{prefix}-icon"), entry, icon, starred);
        };
        let scale = (picture as f32 / ready.width as f32).min(picture as f32 / ready.height as f32);
        let (w, h) = (
            (ready.width as f32 * scale).round().max(1.0),
            (ready.height as f32 * scale).round().max(1.0),
        );
        Element::image(format!("{prefix}-thumb"), ready.source.clone()).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(w),
                height: Dimension::Px(h),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
    }
}

fn picture_frame(picture: Element<Msg>) -> Element<Msg> {
    Element::container("details-picture")
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(PICTURE as f32),
            },
            justify: zelazo::ir::Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(picture)
}

#[cfg(test)]
mod tests {
    #[test]
    fn contents_are_counted_in_words() {
        assert_eq!(super::contents_text(1, 0), "1 folder, 0 files");
        assert_eq!(super::contents_text(2, 1), "2 folders, 1 file");
    }
}
