//! Scrolling a pane while a rubber band is dragged near or past its top or bottom edge, so a band can reach items
//! outside the visible part.

use std::time::Duration;

use zelazo::app::{Task, ViewCx};

use crate::{
    band::BandLayout,
    model::{FileManager, Msg},
    scroll_goal::ScrollGoal,
};

/// How far inside the list the edge zone reaches.
const EDGE_ZONE: f32 = 32.0;
/// Pixels scrolled per tick at the inner border of the zone, times how many zones deep the pointer is.
const STEP: f32 = 12.0;
/// The pointer far past the edge scrolls at most this many steps a tick.
const MAX_DEPTH: f32 = 3.0;
/// A step smaller than this (the list at its end) scrolls nothing.
const MIN_MOVE: f32 = 0.5;
const TICK: Duration = Duration::from_millis(30);
const TIMER: &str = "band-edge";

/// Where the list stood when the pointer last moved: what an edge tick scrolls from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edge {
    /// Signed pixels per tick, 0 outside the edge zones.
    pub speed: f32,
    pub scroll: f64,
    pub view_w: f32,
    pub view_h: f32,
}

impl Edge {
    /// The point of the content is in the visible part of the list.
    pub fn shows(self, (x, y): (f32, f32)) -> bool {
        let y = y - self.scroll as f32;
        (0.0..self.view_w).contains(&x) && (0.0..self.view_h).contains(&y)
    }
}

/// The visible part of a scrolled list, scrolled by `scroll`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub scroll: f64,
    pub width: f32,
    pub height: f32,
}

impl Viewport {
    pub fn of(cx: &ViewCx, list_key: &str) -> Self {
        let (width, height) = cx.viewport(list_key).map_or((0.0, 0.0), |s| (s.width, s.height));
        Self {
            scroll: cx.scroll(list_key).y,
            width,
            height,
        }
    }

    /// The edge scroll for a pointer at `content_y` in the content of the list.
    pub fn edge_at(self, content_y: f32) -> Edge {
        let y = content_y - self.scroll as f32;
        let speed = if y < EDGE_ZONE {
            -((EDGE_ZONE - y) / EDGE_ZONE).min(MAX_DEPTH) * STEP
        } else if y > self.height - EDGE_ZONE {
            ((y - (self.height - EDGE_ZONE)) / EDGE_ZONE).min(MAX_DEPTH) * STEP
        } else {
            0.0
        };
        Edge {
            speed,
            scroll: self.scroll,
            view_w: self.width,
            view_h: self.height,
        }
    }
}

/// Where the list of pane `ti` sits in the pane and how its items lie: what a drag or drop handler on the pane or
/// on a node of the same bounds needs to turn a pointer into content coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneGeometry {
    pub origin: (f32, f32),
    pub layout: BandLayout,
    pub viewport: Viewport,
}

impl FileManager {
    pub(crate) fn pane_geometry(&self, cx: &ViewCx, ti: usize) -> PaneGeometry {
        let (list_key, layout) = match self.tab_at(ti).mode {
            crate::tab::ViewMode::List => (crate::view::files_key(ti), BandLayout::List { row_h: self.row_px }),
            crate::tab::ViewMode::Grid | crate::tab::ViewMode::Compact => {
                let cols = self.grid_columns(cx, ti);
                let cells = self.cells_for(cx, ti);
                let layout = BandLayout::Grid {
                    cols,
                    cell_w: cells.width(),
                    slot_w: Self::slot_for(cx, ti, cols, cells),
                    cell_h: cells.height(),
                };
                (crate::grid_view::grid_key(ti), layout)
            }
        };
        let viewport = Viewport::of(cx, &list_key);
        let list_top = cx
            .size(&format!("t{ti}-files-pane"))
            .zip(cx.viewport(&list_key))
            .map_or(0.0, |(pane, list)| pane.height - list.height);
        PaneGeometry {
            origin: (-1.0, viewport.scroll as f32 - 1.0 - list_top),
            layout,
            viewport,
        }
    }
}

fn content_height(layout: BandLayout, len: usize) -> f64 {
    match layout {
        BandLayout::List { row_h } => len as f64 * f64::from(row_h),
        BandLayout::Grid { cols, cell_h, .. } => len.div_ceil(cols.max(1)) as f64 * f64::from(cell_h),
    }
}

impl FileManager {
    /// Starts the ticks when the pointer of a band or of dragged files enters an edge zone; a tick that finds it gone
    /// ends them.
    pub(crate) fn band_edge_moved(&mut self, edge: Edge, layout: BandLayout) -> Task<Msg> {
        self.band_edge = edge;
        self.band_edge_layout = Some(layout);
        if edge.speed == 0.0 || self.band_ticking || (self.band.is_none() && !self.drag_files) {
            return Task::none();
        }
        self.band_ticking = true;
        Task::timer(TIMER, TICK, Msg::BandEdgeTick)
    }

    pub(crate) fn band_edge_tick(&mut self) -> Task<Msg> {
        let held = self.band.is_some() || self.drag_files;
        let Some(layout) = self.band_edge_layout.filter(|_| held && self.band_edge.speed != 0.0) else {
            self.band_ticking = false;
            return Task::none();
        };
        let max = (content_height(layout, self.tab().len()) - f64::from(self.band_edge.view_h)).max(0.0);
        let target = (self.band_edge.scroll + f64::from(self.band_edge.speed)).clamp(0.0, max);
        let moved = (target - self.band_edge.scroll) as f32;
        if moved.abs() >= MIN_MOVE {
            self.band_edge.scroll = target;
            if let Some(mut band) = self.band {
                band.cur.1 += moved;
                self.band = Some(band);
                self.select_band(band);
            }
            if let Some(ghost) = self.drag_ghost.as_mut().filter(|_| self.drag_files) {
                ghost.1 += moved;
                let at = *ghost;
                self.mark_own_folder(at, (layout, self.band_edge));
            }
            let tab = self.tab_mut();
            tab.scroll_goal = ScrollGoal::Offset(target);
            tab.reveal += 1;
        }
        Task::timer(TIMER, TICK, Msg::BandEdgeTick)
    }

    pub(crate) fn band_edge_stop(&mut self) {
        self.band_edge = Edge::default();
        self.band_edge_layout = None;
        let tab = self.tab_mut();
        if matches!(tab.scroll_goal, ScrollGoal::Offset(_)) {
            tab.scroll_goal = ScrollGoal::Cursor;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport {
        scroll: 100.0,
        width: 300.0,
        height: 400.0,
    };

    #[test]
    fn the_speed_grows_toward_and_past_an_edge() {
        assert_eq!(VIEW.edge_at(300.0).speed, 0.0);
        assert_eq!(VIEW.edge_at(100.0).speed, -STEP);
        assert_eq!(VIEW.edge_at(-500.0).speed, -STEP * MAX_DEPTH);
        assert_eq!(VIEW.edge_at(500.0).speed, STEP);
        assert!(VIEW.edge_at(490.0).speed > 0.0 && VIEW.edge_at(490.0).speed < STEP);
        assert_eq!(VIEW.edge_at(300.0).view_h, 400.0);
    }
}
