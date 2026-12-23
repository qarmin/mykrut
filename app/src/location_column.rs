//! The location column: where each item of the trash came from ("Original location"), or the folder each search result,
//! recent or starred file lives in ("Location"), as Nautilus shows them.

use std::path::Path;

use mykrut_core::FileEntry;
use zelazo::{app::Element, ir::LayoutStyle};

use crate::{
    i18n::tr,
    list_view::{column_layout, list_text_style},
    listing::SortKey,
    model::{FileManager, Msg},
    view::fill,
};

const WIDTH: f32 = 200.0;
/// A split pane is narrow: the column shrinks there instead of leaving search results without their folders.
const SPLIT_WIDTH: f32 = 130.0;

/// The folder of `path`, the home folder written as `~`.
pub fn folder_text(path: &Path, home: Option<&Path>) -> String {
    home_text(path.parent().unwrap_or(path), home)
}

/// `path` with the home folder written as `~`.
pub fn home_text(folder: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

impl FileManager {
    /// Search results and collections always have the column; the trash only outside a split pane, where its items
    /// still sit in one folder anyway.
    fn shows_location(&self, ti: usize) -> bool {
        let tab = self.tab_at(ti);
        tab.search.is_some() || (self.split.is_none() && !tab.origins.is_empty())
    }

    fn location_width(&self) -> f32 {
        let width = if self.split.is_some() { SPLIT_WIDTH } else { WIDTH };
        width * self.list_zoom()
    }

    pub(crate) fn shown_location_width(&self, ti: usize) -> Option<f32> {
        self.shows_location(ti).then(|| self.location_width())
    }

    /// The header title: the trash names where items were deleted from.
    pub(crate) fn location_title(&self, ti: usize) -> &'static str {
        if self.tab_at(ti).in_trash() {
            tr("Original location")
        } else {
            tr("Location")
        }
    }

    pub(crate) fn location_header(&self, ti: usize) -> Option<Element<Msg>> {
        self.shows_location(ti).then(|| {
            let grow = LayoutStyle {
                grow: 1.0,
                ..LayoutStyle::default()
            };
            // the same offset as the resizable columns' headers, whose grab strip sits before the title
            Element::container(format!("t{ti}-colhead-origin"))
                .layout(column_layout(self.location_width()))
                .child(fill(self.header_cell(ti, &format!("t{ti}-"), SortKey::Origin, &grow)))
        })
    }

    pub(crate) fn location_cell(&self, ti: usize, index: usize, entry: &FileEntry) -> Option<Element<Msg>> {
        if !self.shows_location(ti) {
            return None;
        }
        let tab = self.tab_at(ti);
        let path = tab.origins.get(&entry.path).unwrap_or(&entry.path);
        let text = folder_text(path, dirs::home_dir().as_deref());
        Some(
            Element::text(format!("t{ti}-row-{index}-origin"), text)
                .layout(LayoutStyle {
                    align_items: zelazo::ir::Align::Center,
                    ..column_layout(self.location_width())
                })
                .style(list_text_style()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_location_is_the_folder_with_home_as_a_tilde() {
        let home = Some(Path::new("/home/u"));
        assert_eq!(folder_text(Path::new("/home/u/Documents/a.txt"), home), "~/Documents");
        assert_eq!(folder_text(Path::new("/home/u/a.txt"), home), "~");
        assert_eq!(folder_text(Path::new("/media/usb/b.txt"), home), "/media/usb");
    }
}
