//! Rubber-band selection: dragging over rows or cells selects every item the rectangle touches.

use zelazo::{
    app::{DragMove, Element, Task},
    ir::{
        Align, BORDER_WIDTH, Dimension, Edges, FlexDirection, Layer, LayoutStyle, Position, Size, Style, Token,
        tokens::color,
    },
};

use crate::{
    band_edge::Viewport,
    list_view::pane_msg,
    model::{FileManager, Msg},
};

const GHOST_OFFSET: f32 = 14.0;
const GHOST_PAD_X: f32 = 8.0;
const GHOST_PAD_Y: f32 = 3.0;
const GHOST_GAP: f32 = 6.0;
const GHOST_ICON: u32 = 16;
/// A long dragged name ends in an ellipsis instead of stretching the label across the window.
const GHOST_MAX_WIDTH: f32 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BandLayout {
    List {
        row_h: f32,
    },
    /// `slot_w` is the width of a column: a cell of `cell_w` is centered in it, the rest is the gap between cells.
    Grid {
        cols: usize,
        cell_w: f32,
        slot_w: f32,
        cell_h: f32,
    },
}

/// The rectangle in content coordinates of the scrolled list, from where the press began to the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub origin: (f32, f32),
    pub cur: (f32, f32),
    pub layout: BandLayout,
}

impl Band {
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        (
            self.origin.0.min(self.cur.0),
            self.origin.1.min(self.cur.1),
            self.origin.0.max(self.cur.0),
            self.origin.1.max(self.cur.1),
        )
    }

    /// Indexes of the items the rectangle touches, in order.
    pub fn hits(&self, len: usize) -> Vec<usize> {
        let (x0, y0, x1, y1) = self.rect();
        let (y0, y1) = (y0.max(0.0), y1.max(0.0));
        match self.layout {
            BandLayout::List { row_h } => {
                let first = (y0 / row_h).floor() as usize;
                let last = ((y1 / row_h).floor() as usize).min(len.saturating_sub(1));
                (first..=last).filter(|&i| i < len).collect()
            }
            BandLayout::Grid {
                cols,
                cell_w,
                slot_w,
                cell_h,
            } => {
                let cols = cols.max(1);
                let touched_cols: Vec<usize> = (0..cols)
                    .filter(|&col| {
                        let left = col as f32 * slot_w + (slot_w - cell_w) / 2.0;
                        x1 >= left && x0 <= left + cell_w
                    })
                    .collect();
                let (r0, r1) = ((y0 / cell_h).floor() as usize, (y1 / cell_h).floor() as usize);
                let mut hits = Vec::new();
                for row in r0..=r1.min(len / cols) {
                    for &col in &touched_cols {
                        let index = row * cols + col;
                        if index < len {
                            hits.push(index);
                        }
                    }
                }
                hits
            }
        }
    }
}

/// A drag of the pressed node, which sits at `origin` in the content, becomes a step of the band.
pub fn drag_handler(
    active: bool,
    ti: usize,
    origin: (f32, f32),
    layout: BandLayout,
    viewport: Viewport,
) -> impl Fn(DragMove) -> Msg + Send + Sync + 'static {
    move |d| {
        pane_msg(
            active,
            ti,
            Msg::Band {
                at: (origin.0 + d.x, origin.1 + d.y),
                delta: (d.dx, d.dy),
                layout,
                edge: viewport.edge_at(origin.1 + d.y),
                held: d.held,
                local: (d.x, d.y),
            },
        )
    }
}

/// The drag, drop and release handlers of the background of pane `ti`, on the pane or on a node of the same bounds.
pub fn pane_drag(
    element: Element<Msg>,
    active: bool,
    ti: usize,
    geometry: crate::band_edge::PaneGeometry,
    pane_w: f32,
) -> Element<Msg> {
    let crate::band_edge::PaneGeometry {
        origin,
        layout,
        viewport,
    } = geometry;
    element
        .on_pointer_up(pane_msg(active, ti, Msg::BandEnd))
        .on_drag(drag_handler(active, ti, origin, layout, viewport))
        .on_drop(drop_handler(active, ti, origin, layout, pane_w))
}

/// The release of a drag of the node that sits at `origin` in the content of a pane `pane_w` wide.
pub fn drop_handler(
    active: bool,
    ti: usize,
    origin: (f32, f32),
    layout: BandLayout,
    pane_w: f32,
) -> impl Fn(DragMove) -> Msg + Send + Sync + 'static {
    move |d| {
        pane_msg(
            active,
            ti,
            Msg::DragEnd {
                at: (origin.0 + d.x, origin.1 + d.y),
                layout,
                pane_w,
                held: d.held,
                local: (d.x, d.y),
            },
        )
    }
}

/// The outline of the band, a child of the scrolling list so it moves with the content.
/// The outline stays inside the pane (`pane_w` wide, 0 while unknown) when the pointer goes past its edges.
pub fn outline(band: &Band, pane_w: f32) -> Element<Msg> {
    let (x0, y0, x1, y1) = band.rect();
    let right = if pane_w > 0.0 {
        pane_w - 2.0 * BORDER_WIDTH
    } else {
        f32::MAX
    };
    let (x0, y0, x1) = (x0.max(0.0), y0.max(0.0), x1.min(right));
    Element::container("band")
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(y0 + BORDER_WIDTH),
                left: Some(x0 + BORDER_WIDTH),
                right: None,
                bottom: None,
            },
            size: Size {
                width: Dimension::Px((x1 - x0).max(1.0)),
                height: Dimension::Px((y1 - y0).max(1.0)),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            border: Some(Token::new(color::ACCENT)),
            ..Style::default()
        })
}

/// A label with the number of dragged items next to the pointer, a child of the scrolling list like the outline.
pub fn ghost(at: (f32, f32), icon: Option<Element<Msg>>, text: String) -> Element<Msg> {
    Element::container("drag-ghost")
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: Some(at.1 + GHOST_OFFSET),
                left: Some(at.0 + GHOST_OFFSET),
                right: None,
                bottom: None,
            },
            padding: Edges::symmetric(GHOST_PAD_Y, GHOST_PAD_X),
            direction: FlexDirection::Row,
            align_items: Align::Center,
            gap: GHOST_GAP,
            max_size: Size {
                width: Dimension::Px(GHOST_MAX_WIDTH),
                height: Dimension::Auto,
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(color::SURFACE_VARIANT)),
            border: Some(Token::new(color::ACCENT)),
            ..Style::default()
        })
        // Above the panes and unclipped, so the label follows the pointer over the sidebar and the other pane too.
        .layer(Layer::Drag)
        .with_children(icon)
        .child(Element::text("drag-ghost-label", text).ellipsis())
}

impl FileManager {
    /// The ghost of the files being dragged out of pane `ti`, when they are.
    pub(crate) fn drag_ghost_for(&self, ti: usize) -> Option<Element<Msg>> {
        let at = self.drag_ghost.filter(|_| self.drag_files && ti == self.active)?;
        let tab = self.tab_at(ti);
        let first = self
            .drag_paths
            .first()
            .and_then(|path| tab.entries().find(|e| &e.path == path));
        let icon = first.map(|entry| {
            let starred = self.starred.contains(&entry.path);
            crate::icons::for_entry("drag-ghost-icon", entry, GHOST_ICON, starred)
        });
        let text = match (self.drag_paths.as_slice(), first) {
            ([_], Some(entry)) => self
                .drag_op
                .ghost_label_one(&crate::format_util::display_name(entry.name())),
            _ => self.drag_op.ghost_label(self.drag_paths.len()),
        };
        Some(ghost(at, icon, text))
    }

    pub(crate) fn pane_width(cx: &zelazo::app::ViewCx, ti: usize) -> f32 {
        cx.size(&format!("t{ti}-files-pane")).map_or(0.0, |s| s.width)
    }

    /// Selected files released over the other pane or over a folder go there: moved on the same device, copied
    /// otherwise.
    pub(crate) fn drag_end(
        &mut self,
        at: (f32, f32),
        layout: BandLayout,
        pane_w: f32,
        held: zelazo::app::Modifiers,
        window: (f32, f32),
    ) -> Task<Msg> {
        let dragging = std::mem::take(&mut self.drag_files);
        self.drag_op = crate::drop_op::DropOp::Auto;
        let over_tab = self.drop_tab.take();
        let over_place = self.drop_place.take();
        let over_bookmark = std::mem::take(&mut self.drop_bookmark);
        self.drop_target = None;
        self.band = None;
        self.band_edge_stop();
        if dragging {
            self.status_note = None;
        }
        if !dragging || pane_w <= 0.0 {
            return Task::none();
        }
        let paths = std::mem::take(&mut self.drag_paths);
        if over_bookmark {
            self.bookmark_dropped(&paths);
            return Task::none();
        }
        if let Some(place) = over_place {
            return self.drop_into(paths, place, held, window);
        }
        if let Some(tab) = over_tab.filter(|&tab| tab != self.active && tab < self.tabs.len()) {
            let dest = self.tab_at(tab).current.clone();
            return self.drop_into(paths, dest, held, window);
        }
        if (0.0..=pane_w).contains(&at.0) {
            let band = Band {
                origin: at,
                cur: at,
                layout,
            };
            let folder = band
                .hits(self.tab().len())
                .first()
                .and_then(|&i| self.tab().entry(i))
                .filter(|e| e.is_dir() && !paths.contains(&e.path));
            let dest = match folder {
                Some(folder) => folder.path.clone(),
                // A folder that sprang open under the drag takes the files on its background too.
                None if self.tab().current != self.drag_from && !self.tab().in_trash() => self.tab().current.clone(),
                None => return Task::none(),
            };
            return self.drop_into(paths, dest, held, window);
        }
        if let Some(other) = self.other_pane() {
            let dest = self.tab_at(other).current.clone();
            return self.drop_into(paths, dest, held, window);
        }
        Task::none()
    }
    pub(crate) fn begin_press(&mut self, ctrl: bool) {
        self.band = None;
        self.band_base = ctrl.then(|| self.tab().selected.to_vec());
    }

    pub(crate) fn band_step(&mut self, at: (f32, f32), delta: (f32, f32), layout: BandLayout) {
        let band = self.band.get_or_insert(Band {
            origin: (at.0 - delta.0, at.1 - delta.1),
            cur: at,
            layout,
        });
        band.cur = at;
        band.layout = layout;
        let band = *band;
        self.select_band(band);
    }

    /// The selection is what it was when the band began plus every item the band touches.
    pub(crate) fn select_band(&mut self, band: Band) {
        let hits = band.hits(self.tab().len());
        let base = self.band_base.clone().unwrap_or_default();
        let tab = self.tab_mut();
        tab.selected.clear();
        for (path, bytes) in base {
            tab.selected.insert(path, bytes);
        }
        let chosen: Vec<(std::path::PathBuf, crate::selection::Picked)> = hits
            .iter()
            .filter_map(|&i| tab.entry(i))
            .map(|e| (e.path.clone(), crate::selection::Picked::of(e)))
            .collect();
        for (path, bytes) in chosen {
            tab.selected.insert(path, bytes);
        }
        tab.anchor = hits.first().copied();
        tab.cursor = hits.last().copied();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(layout: BandLayout, a: (f32, f32), b: (f32, f32)) -> Band {
        Band {
            origin: a,
            cur: b,
            layout,
        }
    }

    #[test]
    fn list_band_selects_the_rows_it_touches_in_either_direction() {
        let layout = BandLayout::List { row_h: 28.0 };
        assert_eq!(band(layout, (5.0, 30.0), (9.0, 100.0)).hits(10), [1, 2, 3]);
        assert_eq!(band(layout, (5.0, 100.0), (9.0, 30.0)).hits(10), [1, 2, 3]);
        assert_eq!(band(layout, (0.0, 10.0), (0.0, 5000.0)).hits(4), [0, 1, 2, 3]);
        assert_eq!(band(layout, (0.0, 400.0), (0.0, 500.0)).hits(4), Vec::<usize>::new());
    }

    #[test]
    fn grid_band_selects_a_block_of_cells() {
        let layout = BandLayout::Grid {
            cols: 4,
            cell_w: 100.0,
            slot_w: 100.0,
            cell_h: 100.0,
        };
        assert_eq!(band(layout, (150.0, 150.0), (250.0, 250.0)).hits(20), [5, 6, 9, 10]);
        assert_eq!(band(layout, (50.0, 50.0), (950.0, 50.0)).hits(3), [0, 1, 2]);
    }

    #[test]
    fn a_grid_band_in_the_gap_between_cells_selects_nothing() {
        let layout = BandLayout::Grid {
            cols: 3,
            cell_w: 100.0,
            slot_w: 160.0,
            cell_h: 100.0,
        };
        // Cells span 30..130, 190..290 and 350..450.
        assert_eq!(band(layout, (135.0, 10.0), (185.0, 50.0)).hits(9), Vec::<usize>::new());
        assert_eq!(band(layout, (120.0, 10.0), (200.0, 50.0)).hits(9), [0, 1]);
    }
}
