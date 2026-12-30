use mykrut_core::FileEntry;
use zelazo::{
    app::{Element, FileDrop, Space, ViewCx},
    ir::{
        Align, CheckState, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Role, Size, State, Style,
        TextOverflow, Token,
    },
    widgets::{row, virtual_list},
};

use crate::{
    band::BandLayout,
    columns::Column,
    format_util::{display_name, human_size, kind_text},
    grab::Grab,
    i18n::tr,
    icons,
    key_focus::{pane_key, ring},
    listing::SortKey,
    model::{FileManager, Msg},
    scroll_goal::Lines,
    tab::Tab,
    thumb_art,
    view::{files_key, fill, fixed},
};

pub(crate) const GRAB_WIDTH: f32 = 6.0;
const ICON: u32 = 22;
const SORT_ARROW: u32 = 14;
const SORT_UP_ICON: &str = "sort-up";
const SORT_DOWN_ICON: &str = "sort-down";
const STAR_ICON: u32 = 16;
const STAR_ICON_NAME: &str = "starred";
/// The Created cell of a file system that records no birth time.
const UNKNOWN_TIME: &str = "-";
/// The expander slot of a folder row, its icon, and how far each level of expanded folders is indented.
const EXPANDER: f32 = 18.0;
const EXPANDER_ICON: u32 = 14;
const EXPANDER_INDENT: f32 = 18.0;
const EXPANDER_OPEN_ICON: &str = "expander-open";
const EXPANDER_CLOSED_ICON: &str = "expander-closed";
/// The star header is only 40 px wide: room for the star and the sort arrow.
const STAR_HEADER_PAD: f32 = 2.0;
/// Room above and below the column titles.
const HEADER_PAD: f32 = 2.0;

/// Files dragged in from another application land where they are let go: in the folder at `row`, else in that of the pane.
pub fn takes_files(element: Element<Msg>, tab: usize, row: Option<usize>) -> Element<Msg> {
    element.on_files(move |drop| {
        Some(match drop {
            FileDrop::Dropped(paths) => Msg::DropFiles {
                tab,
                row,
                paths: paths.clone(),
            },
            FileDrop::Hovered(_) => Msg::FilesOver { tab, row, over: true },
            FileDrop::Left => Msg::FilesOver { tab, row, over: false },
        })
    })
}

/// Events from the inactive pane first make its tab the active one.
pub fn pane_msg(active: bool, ti: usize, msg: Msg) -> Msg {
    if active { msg } else { Msg::Activate(ti, Box::new(msg)) }
}

/// Same offset as the grab handle in the header, so header text and cells line up.
const MIN_NAME_WIDTH: f32 = 120.0;

pub(crate) fn list_text_style() -> Style {
    Style {
        typography: Some(Token::new(crate::settings_ui::LIST_TYPE)),
        ..Style::default().text_overflow(TextOverflow::Ellipsis)
    }
}

pub(crate) fn column_layout(width: f32) -> LayoutStyle {
    LayoutStyle {
        padding: Edges {
            left: GRAB_WIDTH,
            ..Edges::all(0.0)
        },
        ..fixed(width)
    }
}

fn star_size(zoom: f32) -> u32 {
    (STAR_ICON as f32 * zoom).round() as u32
}

/// Nautilus' star column: a filled star on a starred item, a faint outline on the others; a click toggles it.
fn star_cell(key: String, entry: &FileEntry, starred: bool, zoom: f32, layout: LayoutStyle) -> Element<Msg> {
    let icon = if starred {
        icons::themed(format!("{key}-icon"), STAR_ICON_NAME, star_size(zoom))
    } else {
        icons::mono(format!("{key}-icon"), STAR_ICON_NAME, star_size(zoom)).style(Style {
            foreground: Some(Token::new(zelazo::ir::tokens::color::ON_SURFACE_MUTED)),
            ..Style::default()
        })
    };
    Element::new(key, Role::Button)
        .named(if starred { tr("Unstar") } else { tr("Star") })
        .state(State {
            checked: Some(if starred { CheckState::On } else { CheckState::Off }),
            ..State::default()
        })
        .layout(LayoutStyle {
            align_items: Align::Center,
            justify: Justify::Center,
            ..layout
        })
        .child(icon)
        .on_press(Msg::StarPath(entry.path.clone(), !starred))
}

impl FileManager {
    /// How much larger than the default the list is drawn: row height, columns, icons and text grow together.
    pub(crate) fn list_zoom(&self) -> f32 {
        self.row_px / crate::view::ROW_HEIGHT
    }

    /// A fixed-width header whose left edge drags the column width.
    fn sized_header(&self, cx: &ViewCx, ti: usize, pre: &str, column: Column, width: f32) -> Element<Msg> {
        let scale = width / self.column_width(column);
        let index = column.index();
        let grab = Element::new(format!("{pre}grab-{index}"), Role::Group)
            .named(tr("Resize column"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(GRAB_WIDTH),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .cursor(zelazo::ir::Cursor::ColResize)
            .on_drag(move |drag| Msg::ResizeColumn(column, (width - drag.dx) / scale));
        let grab = self.passed_by_tab(cx, grab);
        let cell = fill(self.header_cell(
            ti,
            pre,
            column.sort_key(),
            &LayoutStyle {
                grow: 1.0,
                ..LayoutStyle::default()
            },
        ));
        Element::container(format!("{pre}colhead-{index}"))
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Stretch,
                overflow_x: Overflow::Clip,
                ..fixed(width)
            })
            .child(grab)
            .child(self.movable_header(cx, ti, column, cell))
    }

    pub(crate) fn header_cell(&self, ti: usize, pre: &str, key: SortKey, layout: &LayoutStyle) -> Element<Msg> {
        let sort = self.tab_at(ti).sort;
        let arrow = (sort.key == key).then_some(if sort.descending { SORT_DOWN_ICON } else { SORT_UP_ICON });
        let id = format!("{pre}sort-{}", key.index());
        let name = match key {
            SortKey::Modified if self.tab_at(ti).in_trash() => tr("Deleted"),
            SortKey::Origin => self.location_title(ti),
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
                padding: Edges::symmetric(if key == SortKey::Starred { STAR_HEADER_PAD } else { 6.0 }, 0.0),
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(Style {
                foreground: Some(Token::new(zelazo::ir::tokens::color::ON_SURFACE)),
                ..Style::default()
            })
            .child(match key {
                SortKey::Starred => icons::mono(format!("{id}-icon"), STAR_ICON_NAME, star_size(self.list_zoom())),
                _ => Element::text(format!("{id}-label"), label).style(list_text_style()),
            })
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
        let columns = self.drawn_columns(cx, ti);
        let mut cells = vec![self.header_cell(ti, &pre, SortKey::Name, &name_layout)];
        cells.extend(self.location_header(ti));
        cells.extend(
            columns
                .iter()
                .map(|&(column, width)| self.sized_header(cx, ti, &pre, column, width)),
        );
        let header = row(cx, &format!("{pre}list-header"), Space::Xs, cells);
        let header = self.passed_by_tab(cx, header);
        let header = header
            .map_node(|mut n| {
                n.layout.padding = Edges::symmetric(HEADER_PAD, 9.0);
                n.style.fill = Some(Token::new(crate::palette::BAR));
                n.layout.overflow_x = Overflow::Clip;
                n
            })
            .on_context_menu(move |p| pane_msg(active, ti, Msg::OpenHeaderMenu(p.window_x, p.window_y)));
        let mut list = virtual_list(cx, &files_key, tr("Files"), tab.len(), self.row_px);
        let lines = |height| Lines { height, cols: 1 };
        if let Some(y) = tab.wanted_scroll(cx, &files_key, lines(self.row_px), |old| lines(old.row_px)) {
            list = list.scroll_to(tab.scroll_request(), y);
        }
        let mut rows = list
            .build(|i| self.file_row(cx, ti, i, &columns))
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
                overflow_x: Overflow::Clip,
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
            Some(note) => pane.child(header).child(note),
            None => pane.child(header).child(fill(rows)),
        };
        pane.with_children(ring(cx, ti))
    }

    fn file_row(&self, cx: &ViewCx, ti: usize, index: usize, columns: &[(Column, f32)]) -> Element<Msg> {
        let tab = self.tab_at(ti);
        let pre = format!("t{ti}-");
        let active = ti == self.active;
        let zoom = self.list_zoom();
        let Some(entry) = tab.entry(index) else {
            return Element::container(format!("{pre}row-empty-{index}"));
        };
        let selected = tab.selected.contains(&entry.path);
        let cut = self.clipboard.is_cut(&entry.path);
        let cell = |key: &str, text: String, layout: LayoutStyle| {
            Element::text(format!("{pre}row-{index}-{key}"), text)
                .layout(LayoutStyle {
                    align_items: Align::Center,
                    ..layout
                })
                .style(list_text_style())
        };
        let expander = self
            .expander(tab, ti, index, entry, zoom)
            .map(|mark| self.passed_by_tab(cx, mark));
        let name = row(
            cx,
            &format!("{pre}row-{index}-namebox"),
            Space::Sm,
            expander.into_iter().chain([
                self.row_art(&pre, index, entry, zoom),
                // the middle goes, so a long name keeps its number and extension in sight, like Nautilus' list
                fill(cell("name", display_name(entry.name()).into_owned(), LayoutStyle::default()).ellipsis_middle()),
            ]),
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
        // a selected node takes the `-selected` variant of its fill, which follows the desktop's accent color
        let base = if selected {
            zelazo::ir::tokens::color::SURFACE
        } else if tab.cursor == Some(index) {
            zelazo::ir::tokens::color::SURFACE_VARIANT
        } else if index % 2 == 1 {
            crate::palette::ROW_ALT
        } else {
            crate::palette::ROW
        };
        let grab = {
            let (pad, gap) = (cx.space(Space::Sm), cx.space(Space::Sm));
            let indent = if self.behavior.expandable && tab.can_expand() {
                (EXPANDER + crate::expand::depth(&tab.current, &entry.path) as f32 * EXPANDER_INDENT) * zoom + gap
            } else {
                0.0
            };
            let icon = pad + indent;
            let box_end = cx
                .size(&format!("{pre}row-{index}-namebox"))
                .map_or(f32::MAX, |s| pad + s.width);
            Grab::line(
                icon,
                icon + ICON as f32 * zoom + gap,
                &display_name(entry.name()),
                zoom,
                box_end,
            )
        };
        let landing = entry.is_dir() && self.drop_target == Some((ti, index));
        element = element.style(Style {
            fill: Some(Token::new(base)),
            border: landing.then(|| Token::new(zelazo::ir::tokens::color::ACCENT)),
            ..Style::default()
        });
        if entry.is_dir() {
            element = takes_files(element, ti, Some(index));
        }
        if entry.is_dir() && !active {
            element = element.on_hover(move |over| Msg::DropOver {
                tab: ti,
                row: index,
                over,
            });
        }
        let element = element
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
                (0.0, index as f32 * self.row_px),
                BandLayout::List { row_h: self.row_px },
                crate::band_edge::Viewport::of(cx, &files_key(ti)),
            ))
            .on_drop(crate::band::drop_handler(
                active,
                ti,
                (0.0, index as f32 * self.row_px),
                BandLayout::List { row_h: self.row_px },
                crate::band_edge::Viewport::of(cx, &files_key(ti)),
            ))
            .child(crate::held_files::dimmed(name, cut))
            .with_children(self.full_name(
                cx,
                &format!("{pre}row-{index}"),
                || cx.size(&format!("{pre}row-{index}-name")).map(|label| label.width),
                entry.name(),
                std::num::NonZeroU8::MIN,
                &list_text_style(),
            ))
            .with_children(self.location_cell(ti, index, entry))
            .with_children(columns.iter().map(|&(column, width)| {
                let layout = column_layout(width);
                match column {
                    Column::Starred => self.passed_by_tab(
                        cx,
                        star_cell(
                            format!("{pre}row-{index}-{}", column.key()),
                            entry,
                            self.starred.contains(&entry.path),
                            zoom,
                            layout,
                        ),
                    ),
                    _ => cell(column.key(), self.cell_text(column, entry), layout),
                }
            }));
        self.with_rename_popover(cx, (ti, index), entry.is_dir(), self.item_of(cx, ti, element))
    }

    /// The thumbnail of an image, PDF or video when it is ready (like Nautilus and Nemo lists), else the icon.
    fn row_art(&self, pre: &str, index: usize, entry: &FileEntry, zoom: f32) -> Element<Msg> {
        let size = (ICON as f32 * zoom).round() as u32;
        let marks = self.marks(&entry.path);
        match self.thumbs.ready(&entry.path) {
            Some(ready) => thumb_art::squared(&format!("{pre}row-{index}"), ready, size, marks),
            None => icons::for_entry(format!("{pre}row-{index}-icon"), entry, size, marks),
        }
    }

    /// With expandable folders: the indent of the row's depth and an expander (an empty slot for a file, so names
    /// line up).
    fn expander(&self, tab: &Tab, ti: usize, index: usize, entry: &FileEntry, zoom: f32) -> Option<Element<Msg>> {
        if !self.behavior.expandable || !tab.can_expand() {
            return None;
        }
        let side = EXPANDER * zoom;
        let indent = crate::expand::depth(&tab.current, &entry.path) as f32 * EXPANDER_INDENT * zoom;
        let key = format!("t{ti}-row-{index}-expander");
        let layout = LayoutStyle {
            size: Size {
                width: Dimension::Px(side),
                height: Dimension::Px(side),
            },
            margin: Edges {
                left: indent,
                ..Edges::default()
            },
            shrink: 0.0,
            align_items: Align::Center,
            justify: Justify::Center,
            ..LayoutStyle::default()
        };
        if !entry.is_dir() {
            return Some(Element::container(key).layout(layout));
        }
        let open = tab.is_expanded(&entry.path);
        let (icon, name) = if open {
            (EXPANDER_OPEN_ICON, tr("Collapse"))
        } else {
            (EXPANDER_CLOSED_ICON, tr("Expand"))
        };
        Some(
            Element::new(key.as_str(), Role::Button)
                .named(name)
                .state(State {
                    expanded: Some(open),
                    ..State::default()
                })
                .layout(layout)
                .child(icons::mono(
                    format!("{key}-icon"),
                    icon,
                    (EXPANDER_ICON as f32 * zoom).round() as u32,
                ))
                .on_press(pane_msg(
                    ti == self.active,
                    ti,
                    Msg::ToggleExpand { tab: ti, row: index },
                )),
        )
    }

    pub(crate) fn cell_text(&self, column: Column, entry: &FileEntry) -> String {
        match column {
            Column::Starred => String::new(),
            Column::Size if entry.is_dir() => self.folder_size_text(entry),
            Column::Size => human_size(entry.size),
            Column::Modified => self.behavior.date_format.text(entry.mtime),
            Column::Kind => kind_text(entry.mime, entry.is_dir()),
            Column::Permissions => crate::columns::permissions_text(entry),
            Column::Owner => crate::columns::owner_text(entry),
            Column::Group => crate::columns::group_text(entry),
            Column::Created => entry
                .created
                .map_or_else(|| UNKNOWN_TIME.to_owned(), |time| self.behavior.date_format.text(time)),
            Column::Accessed => self.behavior.date_format.text(entry.accessed),
        }
    }
}
