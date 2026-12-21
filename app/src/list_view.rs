use zelazo::{
    app::{Element, FileDrop, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, State, Style, TextOverflow, Token,
    },
    widgets::{button, row, virtual_list},
};

use crate::{
    band::BandLayout,
    format_util::{display_name, human_mtime, human_size, kind_text},
    icons,
    listing::SortKey,
    model::{FileManager, Msg},
    tab::Tab,
    view::{files_key, fill, fixed},
};

const GRAB_WIDTH: f32 = 6.0;
const ICON: u32 = 20;
const SORT_ARROW: u32 = 14;
const SORT_UP_ICON: &str = "sort-up";
const SORT_DOWN_ICON: &str = "sort-down";

/// Files dragged in from another application are copied into the current folder.
pub fn drop_message(drop: &FileDrop) -> Option<Msg> {
    match drop {
        FileDrop::Dropped(paths) => Some(Msg::DropFiles(paths.clone())),
        _ => None,
    }
}

/// Events from the inactive pane first make its tab the active one.
pub fn pane_msg(active: bool, ti: usize, msg: Msg) -> Msg {
    if active { msg } else { Msg::Activate(ti, Box::new(msg)) }
}

/// Same offset as the grab handle in the header, so header text and cells line up.
const MIN_NAME_WIDTH: f32 = 120.0;

fn list_text_style() -> Style {
    Style {
        typography: Some(Token::new(crate::settings_ui::LIST_TYPE)),
        ..Style::default().text_overflow(TextOverflow::Ellipsis)
    }
}

fn column_layout(width: f32) -> LayoutStyle {
    LayoutStyle {
        padding: Edges {
            left: GRAB_WIDTH,
            ..Edges::all(0.0)
        },
        ..fixed(width)
    }
}

impl FileManager {
    /// How much larger than the default the list is drawn: row height, columns, icons and text grow together.
    pub(crate) fn list_zoom(&self) -> f32 {
        self.row_px / crate::view::ROW_HEIGHT
    }

    /// The type column is dropped in split view, where panes are too narrow for it.
    fn visible_columns(&self) -> [bool; 3] {
        let [size, modified, kind] = self.columns;
        [size, modified, kind && self.split.is_none()]
    }

    /// A fixed-width header whose left edge drags the column width.
    fn sized_header(&self, ti: usize, pre: &str, column: usize, key: SortKey) -> Element<Msg> {
        let zoom = self.list_zoom();
        let width = self.col_widths.get(column).copied().unwrap_or(100.0) * zoom;
        let grab = Element::new(format!("{pre}grab-{column}"), Role::Group)
            .named("Resize column")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(GRAB_WIDTH),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .cursor(zelazo::ir::Cursor::ColResize)
            .on_drag(move |drag| Msg::ResizeColumn(column, (width - drag.dx) / zoom));
        let cell = fill(self.header_cell(
            ti,
            pre,
            key,
            &LayoutStyle {
                grow: 1.0,
                ..LayoutStyle::default()
            },
        ));
        Element::container(format!("{pre}colhead-{column}"))
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Stretch,
                overflow_x: Overflow::Clip,
                ..fixed(width)
            })
            .child(grab)
            .child(cell)
    }

    fn header_cell(&self, ti: usize, pre: &str, key: SortKey, layout: &LayoutStyle) -> Element<Msg> {
        let sort = self.tab_at(ti).sort;
        let arrow = (sort.key == key).then_some(if sort.descending { SORT_DOWN_ICON } else { SORT_UP_ICON });
        let id = format!("{pre}sort-{}", key.index());
        let name = match key {
            SortKey::Modified if self.tab().in_trash() => "Deleted",
            _ => key.label(),
        };
        let label = name.to_owned();
        let basis = if layout.grow > 0.0 {
            Dimension::Px(0.0)
        } else {
            Dimension::Auto
        };
        Element::new(id.as_str(), Role::Button)
            .named(label.clone())
            .layout(LayoutStyle {
                size: layout.size,
                grow: layout.grow,
                shrink: layout.shrink,
                basis,
                min_size: Size {
                    width: if layout.grow > 0.0 {
                        Dimension::Px(MIN_NAME_WIDTH * self.list_zoom())
                    } else {
                        Dimension::Auto
                    },
                    height: Dimension::Auto,
                },
                direction: FlexDirection::Row,
                align_items: Align::Center,
                padding: Edges::symmetric(6.0, 0.0),
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(Style {
                foreground: Some(Token::new(zelazo::ir::tokens::color::ON_SURFACE)),
                ..Style::default()
            })
            .child(Element::text(format!("{id}-label"), label).style(list_text_style()))
            .with_children(arrow.map(|name| icons::mono(format!("{id}-arrow"), name, SORT_ARROW)))
            .on_press(pane_msg(ti == self.active, ti, Msg::SortBy(key)))
    }

    pub(crate) fn list(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let tab = self.tab_at(ti);
        let files_key = files_key(ti);
        let active = ti == self.active;
        let pre = format!("t{ti}-");
        let name_layout = LayoutStyle {
            grow: 1.0,
            ..LayoutStyle::default()
        };
        let [show_size, show_modified, show_kind] = self.visible_columns();
        let mut cells = vec![self.header_cell(ti, &pre, SortKey::Name, &name_layout)];
        if show_size {
            cells.push(self.sized_header(ti, &pre, 0, SortKey::Size));
        }
        if show_modified {
            cells.push(self.sized_header(ti, &pre, 1, SortKey::Modified));
        }
        if show_kind {
            cells.push(self.sized_header(ti, &pre, 2, SortKey::Kind));
        }
        let header = row(cx, &format!("{pre}list-header"), Space::Xs, cells);
        let header = header.map_node(|mut n| {
            n.layout.padding = Edges::symmetric(0.0, 9.0);
            n.layout.overflow_x = Overflow::Clip;
            n
        });
        let mut list = virtual_list(cx, &files_key, "Files", tab.len(), self.row_px);
        if let Some(y) = tab.edge_scroll {
            list = list.scroll_to(tab.reveal, y);
        } else if let Some(row) = tab.cursor.filter(|_| tab.reveal > 0) {
            let height = cx.viewport(&files_key).map_or(400.0, |s| s.height - 2.0);
            let y = Tab::reveal_offset(row, self.row_px, cx.scroll(&files_key).y, height);
            list = list.scroll_to(tab.reveal, y);
        }
        let mut rows = list.build(|i| self.file_row(cx, ti, i));
        if let Some(ghost) = self.drag_ghost_for(ti) {
            rows = rows.child(ghost);
        }
        if let Some(band) = self.band.filter(|_| active) {
            rows = rows.child(crate::band::outline(&band));
        }
        let pane_key = format!("{pre}files-pane");
        let list_top = cx
            .size(&pane_key)
            .zip(cx.viewport(&files_key))
            .map_or(0.0, |(pane, list)| pane.height - list.height);
        let origin = (-1.0, cx.scroll(&files_key).y as f32 - 1.0 - list_top);
        let mut pane = Element::container(pane_key)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenMenu(p.window_x, p.window_y, None)))
            .on_pointer_down(move |_| pane_msg(active, ti, Msg::BackgroundDown))
            .on_pointer_up(pane_msg(active, ti, Msg::BandEnd))
            .on_pinch(move |p| pane_msg(active, ti, Msg::ZoomBy(p.scale)))
            .on_drag(crate::band::drag_handler(
                active,
                ti,
                origin,
                BandLayout::List { row_h: self.row_px },
                crate::band_edge::Viewport::of(cx, &files_key),
            ))
            .on_drop(crate::band::drop_handler(
                active,
                ti,
                origin,
                BandLayout::List { row_h: self.row_px },
                Self::pane_width(cx, ti),
            ))
            .on_files(drop_message);
        if tab.in_trash() {
            pane = pane.child(self.trash_bar(cx, ti));
        }
        match self.placeholder(ti) {
            Some(note) => pane.child(header).child(note),
            None => pane.child(header).child(fill(rows)),
        }
    }

    pub(crate) fn trash_bar(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let can_restore = !self.tab_at(ti).selected.is_empty();
        row(
            cx,
            "trash-bar",
            Space::Sm,
            [
                fill(zelazo::widgets::muted("trash-note", "Items in the trash")),
                button(cx, "trash-restore", "Restore")
                    .secondary()
                    .disabled(!can_restore)
                    .build::<Msg>()
                    .on_press(Msg::RestoreSelected),
                button(cx, "trash-empty", "Empty trash")
                    .danger()
                    .on_press(Msg::EmptyTrash),
            ],
        )
    }

    fn file_row(&self, cx: &ViewCx, ti: usize, index: usize) -> Element<Msg> {
        let tab = self.tab_at(ti);
        let pre = format!("t{ti}-");
        let active = ti == self.active;
        let [show_size, show_modified, show_kind] = self.visible_columns();
        let zoom = self.list_zoom();
        let Some(entry) = tab.entry(index) else {
            return Element::container(format!("{pre}row-empty-{index}"));
        };
        let selected = tab.selected.contains(&entry.path);
        let size = if entry.is_dir() {
            String::new()
        } else {
            human_size(entry.size)
        };
        let cell = |key: &str, text: String, layout: LayoutStyle| {
            Element::text(format!("{pre}row-{index}-{key}"), text)
                .layout(LayoutStyle {
                    align_items: Align::Center,
                    ..layout
                })
                .style(list_text_style())
        };
        let name = row(
            cx,
            &format!("{pre}row-{index}-namebox"),
            Space::Sm,
            [
                icons::for_entry(
                    format!("{pre}row-{index}-icon"),
                    entry,
                    (ICON as f32 * zoom).round() as u32,
                ),
                fill(cell(
                    "name",
                    display_name(entry.name()).into_owned(),
                    LayoutStyle::default(),
                )),
            ],
        )
        .map_node(|mut n| {
            n.layout.grow = 1.0;
            n.layout.basis = Dimension::Px(0.0);
            n.layout.align_items = Align::Center;
            n.layout.min_size.width = Dimension::Px(MIN_NAME_WIDTH * self.list_zoom());
            n
        });
        let mut element = Element::new(format!("{pre}row-{index}"), Role::ListItem)
            .named(entry.name().to_owned())
            .state(State {
                selected,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
                overflow_x: Overflow::Clip,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.row_px),
                },
                ..LayoutStyle::default()
            });
        let base = if selected {
            zelazo::ir::tokens::color::SELECTION
        } else if tab.cursor == Some(index) {
            zelazo::ir::tokens::color::SURFACE_VARIANT
        } else {
            zelazo::ir::tokens::color::SURFACE
        };
        let landing = entry.is_dir() && self.drop_target == Some((ti, index));
        element = element.style(Style {
            fill: Some(Token::new(base)),
            border: landing.then(|| Token::new(zelazo::ir::tokens::color::ACCENT)),
            ..Style::default()
        });
        if entry.is_dir() {
            element = element.on_hover(move |over| Msg::DropOver {
                tab: ti,
                row: index,
                over,
            });
        }
        element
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
            .on_drag(crate::band::drag_handler(
                active,
                ti,
                (0.0, index as f32 * self.row_px),
                BandLayout::List { row_h: self.row_px },
                crate::band_edge::Viewport::of(cx, &files_key(ti)),
            ))
            .on_drop(crate::band::drop_handler(
                active,
                ti,
                (0.0, index as f32 * self.row_px),
                BandLayout::List { row_h: self.row_px },
                Self::pane_width(cx, ti),
            ))
            .child(name)
            .with_children(show_size.then(|| cell("size", size, column_layout(self.col_widths[0] * zoom))))
            .with_children(show_modified.then(|| {
                cell(
                    "modified",
                    human_mtime(entry.mtime),
                    column_layout(self.col_widths[1] * zoom),
                )
            }))
            .with_children(show_kind.then(|| {
                cell(
                    "kind",
                    kind_text(entry.mime.as_deref(), entry.is_dir()),
                    column_layout(self.col_widths[2] * zoom),
                )
            }))
    }
}
