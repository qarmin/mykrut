use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Role, Size, State, Style, TextAlign,
        TextOverflow, Token, tokens::color,
    },
    widgets::{button, row, virtual_list},
};

use crate::{
    band::BandLayout,
    icons,
    list_view::pane_msg,
    listing::SortKey,
    model::{FileManager, Msg},
    tab::Tab,
    view::fill,
};

pub fn grid_key(ti: usize) -> String {
    format!("grid-{ti}")
}
const CELL_PAD: f32 = 8.0;
const LABEL_HEIGHT: f32 = 34.0;
/// Empty space above and below a cell, so a click between two rows lands on the background.
const ROW_GAP: f32 = 4.0;

pub fn cell_width(item_size: u32) -> f32 {
    item_size as f32 + 2.0 * CELL_PAD
}

/// The height of what a cell shows and answers clicks on.
fn cell_box_height(item_size: u32) -> f32 {
    item_size as f32 + LABEL_HEIGHT + 2.0 * CELL_PAD
}

/// The height of a line of cells: a cell and the gap above and below it.
pub fn cell_height(item_size: u32) -> f32 {
    cell_box_height(item_size) + 2.0 * ROW_GAP
}

/// The item size, shrunk when even one column of it would not fit in a pane `width` pixels wide.
pub fn fitted_item(width: f32, item_size: u32) -> u32 {
    let room = (width - 2.0 - 2.0 * CELL_PAD).max(32.0) as u32;
    item_size.min(room)
}

/// Columns that fit in a grid `width` pixels wide (inside the list border).
pub fn columns_for(width: f32, item_size: u32) -> usize {
    ((width - 2.0) / cell_width(item_size)).floor().max(1.0) as usize
}

/// The width of a column: the cells keep their width and share what is left of the line as gaps between them.
pub fn slot_width(width: f32, cols: usize, item_size: u32) -> f32 {
    ((width - 2.0) / cols.max(1) as f32).max(cell_width(item_size))
}

impl FileManager {
    fn slot_for(cx: &ViewCx, ti: usize, cols: usize, item: u32) -> f32 {
        cx.viewport(&grid_key(ti))
            .map_or(cell_width(item), |s| slot_width(s.width, cols, item))
    }

    pub(crate) fn item_for(&self, cx: &ViewCx, ti: usize) -> u32 {
        cx.viewport(&grid_key(ti))
            .map_or(self.item_size, |s| fitted_item(s.width, self.item_size))
    }

    pub(crate) fn grid_columns(&self, cx: &ViewCx, ti: usize) -> usize {
        cx.viewport(&grid_key(ti))
            .map_or(4, |s| columns_for(s.width, self.item_for(cx, ti)))
    }

    pub(crate) fn grid(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let tab = &self.tab_at(ti);
        let active = ti == self.active;
        let pre = format!("t{ti}-");
        let key = grid_key(ti);
        let cols = self.grid_columns(cx, ti);
        let item = self.item_for(cx, ti);
        let row_h = cell_height(item);
        let total_rows = tab.len().div_ceil(cols);
        let viewport_h = cx.viewport(&key).map_or(600.0, |s| s.height);
        let scroll_y = cx.scroll(&key).y;
        let mut list = virtual_list(cx, &key, "Files", total_rows, row_h).of_items(cols, tab.len());
        if let Some(row) = tab.cursor.filter(|_| tab.reveal > 0).map(|c| c / cols) {
            let y = Tab::reveal_span(
                row as f64 * f64::from(row_h),
                f64::from(row_h),
                scroll_y,
                viewport_h - 2.0,
            );
            list = list.scroll_to(tab.reveal, y);
        }
        let layout = BandLayout::Grid {
            cols,
            cell_w: cell_width(item),
            slot_w: Self::slot_for(cx, ti, cols, item),
            cell_h: row_h,
        };
        let mut rows = list
            .build(|r| self.grid_row(cx, ti, r, cols, item))
            .on_visible(move |range| Msg::GridVisible { tab: ti, range });
        if let Some(ghost) = self.drag_ghost_for(ti) {
            rows = rows.child(ghost);
        }
        if let Some(band) = self.band.filter(|_| active) {
            rows = rows.child(crate::band::outline(&band));
        }
        let pane_key = format!("{pre}files-pane");
        let list_top = cx
            .size(&pane_key)
            .zip(cx.viewport(&key))
            .map_or(0.0, |(pane, list)| pane.height - list.height);
        let origin = (-1.0, scroll_y as f32 - 1.0 - list_top);
        let mut pane = Element::container(pane_key)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenMenu(p.window_x, p.window_y, None)))
            .on_pointer_down(move |_| pane_msg(active, ti, Msg::BackgroundDown))
            .on_pointer_up(pane_msg(active, ti, Msg::BandEnd))
            .on_pinch(move |p| pane_msg(active, ti, Msg::ZoomBy(p.scale)))
            .on_drag(crate::band::drag_handler(active, ti, origin, layout))
            .on_files(crate::list_view::drop_message);
        if tab.in_trash() {
            pane = pane.child(self.trash_bar(cx, ti));
        }
        pane = pane.child(self.grid_sort_bar(cx, ti, &pre));
        match self.placeholder(ti) {
            Some(note) => pane.child(note),
            None => pane.child(fill(rows)),
        }
    }

    fn grid_sort_bar(&self, cx: &ViewCx, ti: usize, pre: &str) -> Element<Msg> {
        let sort = self.tab_at(ti).sort;
        let buttons = SortKey::ALL.map(|key| {
            let arrow = match (sort.key == key, sort.descending) {
                (true, true) => " v",
                (true, false) => " ^",
                _ => "",
            };
            let id = format!("{pre}gridsort-{}", key.index());
            let pick = button(cx, &id, format!("{}{arrow}", key.label()));
            let pick = if sort.key == key {
                pick.secondary()
            } else {
                pick.ghost()
            };
            pick.on_press(pane_msg(ti == self.active, ti, Msg::SortBy(key)))
        });
        row(cx, &format!("{pre}grid-sort-bar"), Space::Xs, buttons)
    }

    fn grid_row(&self, cx: &ViewCx, ti: usize, row: usize, cols: usize, item: u32) -> Element<Msg> {
        let cells: Vec<Element<Msg>> = (row * cols..(row + 1) * cols)
            .filter(|&i| i < self.tab_at(ti).len())
            .map(|i| self.grid_cell(cx, ti, i, item))
            .collect();
        Element::new(format!("t{ti}-gridline-{row}"), Role::Group)
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Center,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(cell_height(item)),
                },
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .with_children(cells)
    }

    fn grid_cell(&self, cx: &ViewCx, ti: usize, index: usize, item: u32) -> Element<Msg> {
        let tab = &self.tab_at(ti);
        let active = ti == self.active;
        let pre = format!("t{ti}-");
        let Some(entry) = tab.entry(index) else {
            return Element::container(format!("{pre}cell-empty-{index}"));
        };
        let selected = tab.selected.contains(&entry.path);
        let cols = self.grid_columns(cx, ti);
        let slot = Self::slot_for(cx, ti, cols, item);
        let gap = slot - cell_width(item);
        let layout = BandLayout::Grid {
            cols,
            cell_w: cell_width(item),
            slot_w: slot,
            cell_h: cell_height(item),
        };
        let cell_x = (index % cols) as f32 * slot + gap / 2.0;
        let cell_y = (index / cols) as f32 * cell_height(item) + (cell_height(item) - cell_box_height(item)) / 2.0;
        let size = item;
        let art: Element<Msg> = match self.thumbs.ready(&entry.path) {
            Some(ready) => {
                let scale = (size as f32 / ready.width as f32).min(size as f32 / ready.height as f32);
                let (w, h) = (
                    (ready.width as f32 * scale).round().max(1.0),
                    (ready.height as f32 * scale).round().max(1.0),
                );
                Element::image(format!("{pre}cell-{index}-thumb"), ready.source.clone()).layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(w),
                        height: Dimension::Px(h),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
            }
            None => icons::for_entry(format!("{pre}cell-{index}-icon"), entry, (size * 6 / 10).max(16)),
        };
        let frame = Element::container(format!("{pre}cell-{index}-art")).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size as f32),
                height: Dimension::Px(size as f32),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let label = Element::text(
            format!("{pre}cell-{index}-name"),
            crate::format_util::display_name(entry.name()).into_owned(),
        )
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size as f32),
                height: Dimension::Px(LABEL_HEIGHT),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(
            Style::default()
                .text_align(TextAlign::Center)
                .text_overflow(TextOverflow::Ellipsis),
        );
        let base = if selected {
            color::SELECTION
        } else if tab.cursor == Some(index) {
            color::SURFACE_VARIANT
        } else {
            color::SURFACE
        };
        let mut style = Style::default().text_align(TextAlign::Center);
        style.fill = Some(Token::new(base));
        if entry.is_dir() && self.drop_target == Some((ti, index)) {
            style.border = Some(Token::new(color::ACCENT));
        }
        let landing_hover = entry.is_dir();
        let cell = Element::new(format!("{pre}cell-{index}"), Role::ListItem)
            .named(entry.name().to_owned())
            .state(State {
                selected,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges::all(CELL_PAD),
                margin: Edges::symmetric(0.0, gap / 2.0),
                size: Size {
                    width: Dimension::Px(cell_width(size)),
                    height: Dimension::Px(cell_box_height(size)),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .on_pointer_down(move |p| {
                pane_msg(
                    active,
                    ti,
                    Msg::RowDown {
                        row: index,
                        modifiers: p.modifiers,
                        clicks: p.clicks,
                    },
                )
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenMenu(p.window_x, p.window_y, Some(index))))
            .on_drag(crate::band::drag_handler(active, ti, (cell_x, cell_y), layout))
            .on_drop(crate::band::drop_handler(
                active,
                ti,
                (cell_x, cell_y),
                layout,
                Self::pane_width(cx, ti),
            ))
            .child(frame.child(art))
            .child(label);
        if landing_hover {
            cell.on_hover(move |over| Msg::DropOver {
                tab: ti,
                row: index,
                over,
            })
        } else {
            cell
        }
    }
}
