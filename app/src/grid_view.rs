use std::num::NonZeroU8;

use mykrut_core::FileEntry;
use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Role, Size, State, Style, TextAlign,
        TextOverflow, Token,
        tokens::{color, radius},
    },
    widgets::virtual_list,
};

use crate::{
    band::BandLayout,
    grab::Grab,
    held_files::{cut_badge, dimmed},
    i18n::tr,
    icons,
    key_focus::{pane_key, ring},
    list_view::{pane_msg, takes_files},
    model::{FileManager, Msg},
    palette::TILE,
    scroll_goal::{ItemSizes, Lines},
    tab::ViewMode,
    thumb_art,
    view::fill,
};

pub fn grid_key(ti: usize) -> String {
    format!("grid-{ti}")
}
const CELL_PAD: f32 = 8.0;
/// A name breaks into this many lines under its icon before it ends in an ellipsis, like Nautilus and Nemo.
const NAME_LINES: NonZeroU8 = NonZeroU8::new(2).unwrap();
/// Two lines of body text and a little room above them.
const LABEL_HEIGHT: f32 = 44.0;
const LABEL_TOP: f32 = 3.0;
/// Room beside and above a name on the fill that marks it as selected.
const NAME_PAD_X: f32 = 4.0;
const NAME_PAD_Y: f32 = 1.0;
/// Ends the key of the box that keeps the place of a name; the name itself is only as wide as its text.
const NAME_BOX: &str = "namebox";
/// One line of caption text under the name.
const CAPTION_HEIGHT: f32 = 20.0;
/// Room for the cell's gap between the name and the caption.
const CAPTION_GAP: f32 = 4.0;
/// Empty space above and below a cell, so a click between two rows lands on the background.
const ROW_GAP: f32 = 4.0;
/// Width of a cell of the compact view: an icon and a name beside it.
pub const COMPACT_WIDTH: f32 = 240.0;
const COMPACT_PAD: f32 = 3.0;
const COMPACT_GAP: f32 = 1.0;

/// The size of the cells of a grid: icons with captions under them, or the compact view's icon and name in a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    /// Side of the picture square.
    pub art: u32,
    pub compact: bool,
    /// A caption line under the name (never in the compact view).
    pub caption: bool,
}

impl Cells {
    pub fn grid(item: u32, caption: bool) -> Self {
        Self {
            art: item,
            compact: false,
            caption,
        }
    }

    /// Compact cells as tall as the rows of the list view.
    pub fn compact(row_px: f32) -> Self {
        Self {
            art: (row_px - 2.0 * COMPACT_PAD).max(12.0) as u32,
            compact: true,
            caption: false,
        }
    }

    pub fn width(self) -> f32 {
        if self.compact {
            COMPACT_WIDTH
        } else {
            self.art as f32 + 2.0 * CELL_PAD
        }
    }

    /// The height of what a cell shows and answers clicks on.
    fn box_height(self) -> f32 {
        if self.compact {
            self.art as f32 + 2.0 * COMPACT_PAD
        } else {
            self.art as f32 + LABEL_HEIGHT + 2.0 * CELL_PAD + self.caption_height()
        }
    }

    fn caption_height(self) -> f32 {
        if self.caption {
            CAPTION_HEIGHT + CAPTION_GAP
        } else {
            0.0
        }
    }

    /// The height of a line of cells: a cell and the gap above and below it.
    pub fn height(self) -> f32 {
        self.box_height() + 2.0 * if self.compact { COMPACT_GAP } else { ROW_GAP }
    }
}

/// The item size, shrunk when even one column of it would not fit in a pane `width` pixels wide.
pub fn fitted_item(width: f32, item_size: u32) -> u32 {
    let room = (width - 2.0 - 2.0 * CELL_PAD).max(32.0) as u32;
    item_size.min(room)
}

/// Columns that fit in a grid `width` pixels wide (inside the list border).
pub fn columns_for(width: f32, cells: Cells) -> usize {
    ((width - 2.0) / cells.width()).floor().max(1.0) as usize
}

/// The side of an icon in a picture square of `art`; thumbnails fill the square.
fn icon_side(art: u32) -> u32 {
    (art * 3 / 4).max(16)
}

/// The width of a column: the cells keep their width and share what is left of the line as gaps between them.
pub fn slot_width(width: f32, cols: usize, cells: Cells) -> f32 {
    ((width - 2.0) / cols.max(1) as f32).max(cells.width())
}

impl FileManager {
    pub(crate) fn slot_for(cx: &ViewCx, ti: usize, cols: usize, cells: Cells) -> f32 {
        cx.viewport(&grid_key(ti))
            .map_or(cells.width(), |s| slot_width(s.width, cols, cells))
    }

    /// The cells of pane `ti`: compact ones in the compact view, else icons fitted to the pane.
    pub(crate) fn cells_for(&self, cx: &ViewCx, ti: usize) -> Cells {
        let sizes = ItemSizes {
            row_px: self.row_px,
            item_size: self.item_size,
        };
        self.cells_sized(cx, ti, sizes)
    }

    fn cells_sized(&self, cx: &ViewCx, ti: usize, sizes: ItemSizes) -> Cells {
        if self.tab_at(ti).mode == ViewMode::Compact {
            return Cells::compact(sizes.row_px);
        }
        Cells::grid(
            cx.viewport(&grid_key(ti))
                .map_or(sizes.item_size, |s| fitted_item(s.width, sizes.item_size)),
            self.behavior.grid_caption.column().is_some(),
        )
    }

    pub(crate) fn grid_columns(&self, cx: &ViewCx, ti: usize) -> usize {
        Self::columns_of(cx, ti, self.cells_for(cx, ti))
    }

    fn columns_of(cx: &ViewCx, ti: usize, cells: Cells) -> usize {
        cx.viewport(&grid_key(ti)).map_or(4, |s| columns_for(s.width, cells))
    }

    pub(crate) fn grid(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let tab = &self.tab_at(ti);
        let active = ti == self.active;
        let key = grid_key(ti);
        let cols = self.grid_columns(cx, ti);
        let cells = self.cells_for(cx, ti);
        let row_h = cells.height();
        let total_rows = tab.len().div_ceil(cols);
        let mut list = virtual_list(cx, &key, tr("Files"), total_rows, row_h).of_items(cols, tab.len());
        let now = Lines { height: row_h, cols };
        let before = |old| {
            let cells = self.cells_sized(cx, ti, old);
            Lines {
                height: cells.height(),
                cols: Self::columns_of(cx, ti, cells),
            }
        };
        if let Some(y) = tab.wanted_scroll(cx, &key, now, before) {
            list = list.scroll_to(tab.scroll_request(), y);
        }
        let mut rows = list
            .build(|r| self.grid_row(cx, ti, r, cols, cells))
            .on_visible(move |range| Msg::GridVisible { tab: ti, range });
        if let Some(ghost) = self.drag_ghost_for(ti) {
            rows = rows.child(ghost);
        }
        if let Some(band) = self.band.filter(|_| active) {
            rows = rows.child(crate::band::outline(&band, Self::pane_width(cx, ti)));
        }
        if let Some(menu) = self.key_menu_in(cx, ti) {
            rows = rows.child(menu);
        }
        let pane = Element::container(pane_key(ti))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenMenu(p.window_x, p.window_y, None)))
            .on_pointer_down(move |p| pane_msg(active, ti, Msg::BackgroundDown(p.modifiers)))
            .on_pinch(move |p| pane_msg(active, ti, Msg::ZoomBy(p.scale)));
        let pane = takes_files(pane, ti, None);
        let pane = crate::band::pane_drag(pane, active, ti, self.pane_geometry(cx, ti));
        let pane = if active {
            pane
        } else {
            pane.on_hover(move |over| Msg::PaneHover { tab: ti, over })
        };
        let pane = match self.placeholder(cx, ti) {
            Some(note) => pane.child(note),
            None => pane.child(fill(rows)),
        };
        pane.with_children(ring(cx, ti))
    }

    fn grid_caption(&self, pre: &str, index: usize, entry: &FileEntry, cells: Cells) -> Option<Element<Msg>> {
        let column = self.behavior.grid_caption.column().filter(|_| cells.caption)?;
        Some(
            Element::text(format!("{pre}cell-{index}-caption"), self.cell_text(column, entry))
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(cells.art as f32),
                        height: Dimension::Px(CAPTION_HEIGHT),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    foreground: Some(Token::new(color::ON_SURFACE_MUTED)),
                    ..Style::default()
                        .text_align(TextAlign::Center)
                        .text_overflow(TextOverflow::Ellipsis)
                }),
        )
    }

    /// The place of a name `size` wide under its icon: the name sits at its top, in the middle.
    fn name_box(key: String, size: f32, label: Element<Msg>) -> Element<Msg> {
        Element::container(key)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                align_items: Align::Center,
                size: Size {
                    width: Dimension::Px(size + 2.0 * NAME_PAD_X),
                    height: Dimension::Px(LABEL_HEIGHT),
                },
                padding: Edges {
                    top: LABEL_TOP - NAME_PAD_Y,
                    ..Edges::default()
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(label)
    }

    fn grid_row(&self, cx: &ViewCx, ti: usize, row: usize, cols: usize, cells: Cells) -> Element<Msg> {
        let items: Vec<Element<Msg>> = (row * cols..(row + 1) * cols)
            .filter(|&i| i < self.tab_at(ti).len())
            .map(|i| self.grid_cell(cx, ti, i, cells))
            .collect();
        Element::new(format!("t{ti}-gridline-{row}"), Role::Group)
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Center,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(cells.height()),
                },
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .with_children(items)
    }

    fn grid_cell(&self, cx: &ViewCx, ti: usize, index: usize, cells: Cells) -> Element<Msg> {
        let tab = &self.tab_at(ti);
        let active = ti == self.active;
        let pre = format!("t{ti}-");
        let Some(entry) = tab.entry(index) else {
            return Element::container(format!("{pre}cell-empty-{index}"));
        };
        let selected = tab.selected.contains(&entry.path);
        let marks = self.marks(&entry.path);
        let cut = self.clipboard.is_cut(&entry.path);
        let cols = self.grid_columns(cx, ti);
        let slot = Self::slot_for(cx, ti, cols, cells);
        let gap = slot - cells.width();
        let layout = BandLayout::Grid {
            cols,
            cell_w: cells.width(),
            slot_w: slot,
            cell_h: cells.height(),
        };
        let cell_x = (index % cols) as f32 * slot + gap / 2.0;
        let cell_y = (index / cols) as f32 * cells.height() + (cells.height() - cells.box_height()) / 2.0;
        let size = cells.art;
        let thumb = if cells.compact {
            None
        } else {
            self.thumbs.ready(&entry.path).or(marks.look.picture)
        };
        let art: Element<Msg> = match thumb {
            Some(ready) => thumb_art::fitted(&format!("{pre}cell-{index}"), ready, size, marks),
            None if cells.compact => icons::for_entry(format!("{pre}cell-{index}-icon"), entry, size, marks),
            None => icons::for_entry(format!("{pre}cell-{index}-icon"), entry, icon_side(size), marks),
        };
        let shown_name = crate::format_util::display_name(entry.name());
        let grab = if cells.compact {
            let name_at = COMPACT_PAD + size as f32 + cx.space(Space::Xs);
            Grab::line(COMPACT_PAD, name_at, &shown_name, 1.0, cells.width() - COMPACT_PAD)
        } else {
            let picture = if thumb.is_some() { size } else { icon_side(size) };
            let gap = cx.space(Space::Xs) + LABEL_TOP;
            Grab::tile(
                CELL_PAD,
                size as f32,
                picture as f32,
                gap,
                &shown_name,
                NAME_LINES.get(),
            )
        };
        let frame = Element::container(format!("{pre}cell-{index}-art")).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size as f32),
                height: Dimension::Px(size as f32),
            },
            justify: Justify::Center,
            align_items: if cells.compact { Align::Center } else { Align::End },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let label = Element::text(format!("{pre}cell-{index}-name"), shown_name.into_owned())
            .layout(if cells.compact {
                LayoutStyle {
                    grow: 1.0,
                    basis: Dimension::Px(0.0),
                    min_size: Size {
                        width: Dimension::Px(0.0),
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                }
            } else {
                LayoutStyle {
                    max_size: Size {
                        width: Dimension::Px(size as f32 + 2.0 * NAME_PAD_X),
                        height: Dimension::Auto,
                    },
                    padding: Edges::symmetric(NAME_PAD_Y, NAME_PAD_X),
                    ..LayoutStyle::default()
                }
            })
            .style(
                Style::default()
                    .text_align(if cells.compact {
                        TextAlign::Start
                    } else {
                        TextAlign::Center
                    })
                    .text_vertical(if cells.compact {
                        TextAlign::Center
                    } else {
                        TextAlign::Start
                    })
                    .text_overflow(if cells.compact {
                        TextOverflow::Ellipsis
                    } else {
                        TextOverflow::EllipsisAfter(NAME_LINES)
                    }),
            );
        let label = if cells.compact {
            label
        } else {
            let label = label.map_node(|mut node| {
                node.style.fill = selected.then(|| Token::new(color::SURFACE));
                node.style.radius = Some(Token::new(radius::SM));
                node
            });
            Self::name_box(format!("{pre}cell-{index}-{NAME_BOX}"), size as f32, label)
        };
        // a selected node takes the `-selected` variant of its fill, which follows the desktop's accent color
        let base = if selected && !cells.compact {
            TILE
        } else if selected {
            color::SURFACE
        } else if tab.cursor == Some(index) {
            color::SURFACE_VARIANT
        } else {
            color::SURFACE
        };
        let mut style = Style {
            fill: Some(Token::new(base)),
            radius: Some(Token::new(radius::MD)),
            ..Style::default()
        };
        if entry.is_dir() && self.drop_target == Some((ti, index)) {
            style.border = Some(Token::new(color::ACCENT));
        }
        let landing_hover = entry.is_dir() && !active;
        let cell = Element::new(format!("{pre}cell-{index}"), Role::ListItem)
            .named(entry.name().to_owned())
            .state(State {
                selected,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: if cells.compact {
                    cx.row_direction()
                } else {
                    FlexDirection::Column
                },
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges::all(if cells.compact { COMPACT_PAD } else { CELL_PAD }),
                margin: Edges::symmetric(0.0, gap / 2.0),
                size: Size {
                    width: Dimension::Px(cells.width()),
                    height: Dimension::Px(cells.box_height()),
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
                        origin: (p.window_x - p.x, p.window_y - p.y),
                        on_item: grab.holds(p.x, p.y),
                    },
                )
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenMenu(p.window_x, p.window_y, Some(index))))
            .on_middle_press(move |_| pane_msg(active, ti, Msg::MiddleClickRow(index)))
            .on_press(pane_msg(active, ti, Msg::RowClick(index)))
            .on_drag(crate::band::drag_handler(
                active,
                ti,
                (cell_x, cell_y),
                layout,
                crate::band_edge::Viewport::of(cx, &grid_key(ti)),
            ))
            .on_drop(crate::band::drop_handler(
                active,
                ti,
                (cell_x, cell_y),
                layout,
                crate::band_edge::Viewport::of(cx, &grid_key(ti)),
            ))
            .child(dimmed(frame.child(art), cut))
            .child(dimmed(label, cut))
            .with_children((cut && !cells.compact).then(|| cut_badge(format!("{pre}cell-{index}-cut"))))
            .with_children(self.grid_caption(&pre, index, entry, cells))
            .with_children(self.full_name(
                cx,
                &format!("{pre}cell-{index}"),
                || {
                    if cells.compact {
                        cx.size(&format!("{pre}cell-{index}-name")).map(|label| label.width)
                    } else {
                        Some(size as f32)
                    }
                },
                entry.name(),
                if cells.compact { NonZeroU8::MIN } else { NAME_LINES },
                &Style::default(),
            ));
        let cell = if entry.is_dir() {
            takes_files(cell, ti, Some(index))
        } else {
            cell
        };
        let cell = if landing_hover {
            cell.on_hover(move |over| Msg::DropOver {
                tab: ti,
                row: index,
                over,
            })
        } else {
            cell
        };
        self.with_rename_popover(cx, (ti, index), entry.is_dir(), self.item_of(cx, ti, cell))
    }
}
