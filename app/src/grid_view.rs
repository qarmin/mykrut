use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::tokens::color;
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Role, Size, State, Style, TextAlign, TextOverflow, Token,
};
use zelazo_widgets::virtual_list;

use crate::icons;
use crate::model::{FileManager, Msg};
use crate::tab::Tab;
use crate::view::fill;

pub const GRID_KEY: &str = "grid";
const CELL_PAD: f32 = 8.0;
const LABEL_HEIGHT: f32 = 34.0;

pub fn cell_width(item_size: u32) -> f32 {
    item_size as f32 + 2.0 * CELL_PAD
}

pub fn cell_height(item_size: u32) -> f32 {
    item_size as f32 + LABEL_HEIGHT + 2.0 * CELL_PAD
}

/// Columns that fit in a grid `width` pixels wide (inside the list border).
pub fn columns_for(width: f32, item_size: u32) -> usize {
    ((width - 2.0) / cell_width(item_size)).floor().max(1.0) as usize
}

impl FileManager {
    pub(crate) fn grid_columns(&self, cx: &ViewCx) -> usize {
        cx.viewport(GRID_KEY).map_or(4, |s| columns_for(s.width, self.item_size))
    }

    pub(crate) fn grid(&self, cx: &ViewCx) -> Element<Msg> {
        let tab = self.tab();
        let cols = self.grid_columns(cx);
        let row_h = cell_height(self.item_size);
        let total_rows = tab.len().div_ceil(cols);
        let viewport_h = cx.viewport(GRID_KEY).map_or(600.0, |s| s.height);
        let scroll_y = cx.scroll(GRID_KEY).y;
        {
            let mut geometry = self.thumbs.geometry.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            *geometry = crate::thumbs::Geometry { cols, row_height: row_h, viewport_height: viewport_h, scroll_y };
        }
        let mut list = virtual_list(cx, GRID_KEY, "Files", total_rows, row_h);
        if let Some(row) = tab.cursor.filter(|_| tab.reveal > 0).map(|c| c / cols) {
            let y = Tab::reveal_span(row as f64 * f64::from(row_h), f64::from(row_h), scroll_y, viewport_h - 2.0);
            list = list.scroll_to(tab.reveal, y);
        }
        let rows = list.build(|r| self.grid_row(cx, r, cols)).on_scroll(|_, y| Msg::GridScrolled(y));
        let mut pane = Element::container("files-pane")
            .layout(LayoutStyle { direction: FlexDirection::Column, ..LayoutStyle::default() })
            .on_context_menu(|p| Msg::OpenMenu(p.x, p.y, None))
            .on_pointer_down(|_| Msg::BackgroundDown)
            .on_files(crate::list_view::drop_message);
        if tab.in_trash() {
            pane = pane.child(self.trash_bar(cx));
        }
        pane.child(fill(rows))
    }

    fn grid_row(&self, cx: &ViewCx, row: usize, cols: usize) -> Element<Msg> {
        let cells: Vec<Element<Msg>> = (row * cols..(row + 1) * cols)
            .filter(|&i| i < self.tab().len())
            .map(|i| self.grid_cell(cx, i))
            .collect();
        Element::new(format!("gridline-{row}"), Role::Group)
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                size: Size { width: Dimension::Percent(100.0), height: Dimension::Px(cell_height(self.item_size)) },
                ..LayoutStyle::default()
            })
            .with_children(cells)
    }

    fn grid_cell(&self, cx: &ViewCx, index: usize) -> Element<Msg> {
        let tab = self.tab();
        let Some(entry) = tab.entry(index) else {
            return Element::container(format!("cell-empty-{index}"));
        };
        let selected = tab.selected.contains(&entry.path);
        let size = self.item_size;
        let art: Element<Msg> = match self.thumbs.ready(&entry.path) {
            Some(ready) => {
                let scale = (size as f32 / ready.width as f32).min(size as f32 / ready.height as f32);
                let (w, h) = ((ready.width as f32 * scale).round().max(1.0), (ready.height as f32 * scale).round().max(1.0));
                Element::image(format!("cell-{index}-thumb"), ready.source.clone()).layout(LayoutStyle {
                    size: Size { width: Dimension::Px(w), height: Dimension::Px(h) },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
            }
            None => icons::for_entry(format!("cell-{index}-icon"), entry, (size * 6 / 10).max(16)),
        };
        let frame = Element::container(format!("cell-{index}-art")).layout(LayoutStyle {
            size: Size { width: Dimension::Px(size as f32), height: Dimension::Px(size as f32) },
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let label = Element::text(format!("cell-{index}-name"), entry.name().to_owned())
            .layout(LayoutStyle {
                size: Size { width: Dimension::Px(size as f32), height: Dimension::Px(LABEL_HEIGHT) },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style::default().text_align(TextAlign::Center).text_overflow(TextOverflow::Ellipsis));
        let base = if selected {
            color::SELECTION
        } else if tab.cursor == Some(index) {
            color::SURFACE_VARIANT
        } else {
            color::SURFACE
        };
        let mut style = Style::default().text_align(TextAlign::Center);
        style.fill = Some(Token::new(base));
        Element::new(format!("cell-{index}"), Role::ListItem)
            .named(entry.name().to_owned())
            .state(State { selected, ..State::default() })
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges::all(CELL_PAD),
                size: Size { width: Dimension::Px(cell_width(size)), height: Dimension::Px(cell_height(size)) },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .on_pointer_down(move |p| Msg::RowDown { row: index, modifiers: p.modifiers, clicks: p.clicks })
            .on_context_menu(move |p| Msg::OpenMenu(p.x, p.y, Some(index)))
            .child(frame.child(art))
            .child(label)
    }
}
