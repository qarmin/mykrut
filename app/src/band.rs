//! Rubber-band selection: dragging over rows or cells selects every item the rectangle touches.

use zelazo::{
    app::{DragMove, Element},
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
) -> Element<Msg> {
    let crate::band_edge::PaneGeometry {
        origin,
        layout,
        viewport,
    } = geometry;
    element
        .on_pointer_up(pane_msg(active, ti, Msg::BandEnd))
        .on_drag(drag_handler(active, ti, origin, layout, viewport))
        .on_drop(drop_handler(active, ti, origin, layout, viewport))
}

/// The release of a drag of the node that sits at `origin` in the content of a pane.
pub fn drop_handler(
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
            Msg::DragEnd {
                at: (origin.0 + d.x, origin.1 + d.y),
                layout,
                edge: viewport.edge_at(origin.1 + d.y),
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
    pub(crate) fn pane_width(cx: &zelazo::app::ViewCx, ti: usize) -> f32 {
        cx.size(&format!("t{ti}-files-pane")).map_or(0.0, |s| s.width)
    }

    /// `travel` is the way from the press to `at`.
    pub(crate) fn band_step(&mut self, at: (f32, f32), travel: (f32, f32), layout: BandLayout) {
        let band = self.band.get_or_insert(Band {
            origin: (at.0 - travel.0, at.1 - travel.1),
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
