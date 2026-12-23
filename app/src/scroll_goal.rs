//! Where the list of a tab scrolls to when `Tab::reveal` is raised.

use std::cell::Cell;

use zelazo::app::ViewCx;

use crate::{
    model::{FileManager, Msg},
    tab::{Tab, ViewMode},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ScrollGoal {
    /// The least that shows the cursor.
    #[default]
    Cursor,
    /// Where a rubber band held at the edge scrolled to.
    Offset(f64),
    /// The items got another size: what was looked at stays where it was.
    Zoomed(Zoomed),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zoomed {
    /// The sizes the items were drawn with before.
    from: ItemSizes,
    /// Set by the first view after the zoom: the request is asked for again whenever the pane gets another size, and by
    /// then the offset is already the new one.
    held: Cell<Option<Held>>,
}

/// An item and where its middle was in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    item: usize,
    middle: f64,
    is_cursor: bool,
    /// The offset last asked for; another one means that the user scrolled since.
    asked: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemSizes {
    pub row_px: f32,
    pub item_size: u32,
}

/// The lines a list or a grid lays its items out in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lines {
    pub height: f32,
    pub cols: usize,
}

impl Lines {
    fn top(self, item: usize) -> f64 {
        (item / self.cols.max(1)) as f64 * f64::from(self.height)
    }

    fn middle(self, item: usize) -> f64 {
        self.top(item) + f64::from(self.height) / 2.0
    }

    /// The item in the middle of a view of `height`.
    fn item_in_middle(self, scroll: f64, height: f64) -> usize {
        let line = ((scroll + height / 2.0) / f64::from(self.height).max(1.0)).max(0.0) as usize;
        line * self.cols + self.cols / 2
    }
}

impl Held {
    /// What is looked at in a view of `height` scrolled to `scroll`: the cursor while it is in sight, else the item in
    /// the middle. A list at its top stays there.
    fn find(cursor: Option<usize>, len: usize, lines: Lines, scroll: f64, height: f64) -> Self {
        let cursor = cursor.filter(|&item| (scroll..scroll + height).contains(&lines.middle(item)));
        let item = cursor.unwrap_or_else(|| lines.item_in_middle(scroll, height).min(len.saturating_sub(1)));
        Self {
            item,
            middle: lines.middle(item) - scroll,
            is_cursor: cursor.is_some(),
            asked: scroll,
        }
    }

    /// The offset that puts the item back where it was, and the cursor fully in sight.
    fn offset(self, len: usize, lines: Lines, view: f32) -> f64 {
        let kept = if self.asked <= 0.0 {
            0.0
        } else {
            lines.middle(self.item) - self.middle
        };
        let shown = if self.is_cursor {
            Tab::reveal_span(lines.top(self.item), f64::from(lines.height), kept, view)
        } else {
            kept
        };
        let content = len.div_ceil(lines.cols.max(1)) as f64 * f64::from(lines.height);
        shown.min(content - f64::from(view)).max(0.0)
    }
}

impl Zoomed {
    fn offset(&self, tab: &Tab, before: impl Fn(ItemSizes) -> Lines, now: Lines, scroll: f64, view: f32) -> f64 {
        let held = match self.held.get() {
            Some(held) if (held.asked - scroll).abs() > 1.0 => return scroll,
            Some(held) => held,
            None => Held::find(tab.cursor, tab.len(), before(self.from), scroll, f64::from(view)),
        };
        let asked = held.offset(tab.len(), now, view);
        self.held.set(Some(Held { asked, ..held }));
        asked
    }
}

impl Tab {
    pub fn show_cursor(&mut self) {
        self.scroll_goal = ScrollGoal::Cursor;
        self.reveal += 1;
    }

    /// The offset the list asks for, `lines_of` giving its lines at the sizes before a zoom step.
    pub(crate) fn wanted_scroll(
        &self,
        cx: &ViewCx,
        key: &str,
        now: Lines,
        lines_of: impl Fn(ItemSizes) -> Lines,
    ) -> Option<f64> {
        let view = cx.viewport(key).map_or(400.0, |s| s.height - 2.0);
        let scroll = self.scroll_from(cx, key);
        match &self.scroll_goal {
            ScrollGoal::Offset(y) => Some(*y),
            ScrollGoal::Zoomed(zoomed) => Some(zoomed.offset(self, lines_of, now, scroll, view)),
            ScrollGoal::Cursor => match self.cursor.filter(|_| self.reveal > 0) {
                Some(item) => Some(Self::reveal_span(now.top(item), f64::from(now.height), scroll, view)),
                None => self.scroll_memory.waiting(),
            },
        }
    }
}

impl FileManager {
    /// Zooms and keeps what the shown panes look at in place.
    pub(crate) fn zoom(&mut self, msg: &Msg) {
        let old = ItemSizes {
            row_px: self.row_px,
            item_size: self.item_size,
        };
        self.apply_zoom(msg);
        let rows = (self.row_px - old.row_px).abs() > f32::EPSILON;
        let icons = self.item_size != old.item_size;
        let shown = self.split.unwrap_or([self.active; 2]);
        for (_, tab) in self.tabs.iter_mut().enumerate().filter(|(ti, _)| shown.contains(ti)) {
            let resized = match tab.mode {
                ViewMode::List | ViewMode::Compact => rows,
                ViewMode::Grid => icons,
            };
            if resized {
                // of two steps between two views the first one knows what was drawn
                if !matches!(&tab.scroll_goal, ScrollGoal::Zoomed(zoomed) if zoomed.held.get().is_none()) {
                    tab.scroll_goal = ScrollGoal::Zoomed(Zoomed {
                        from: old,
                        held: Cell::new(None),
                    });
                }
                tab.reveal += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: f32 = 400.0;
    const LEN: usize = 1000;

    fn after_zoom(cursor: Option<usize>, len: usize, old: Lines, new: Lines, scroll: f64, view: f32) -> f64 {
        Held::find(cursor, len, old, scroll, f64::from(view)).offset(len, new, view)
    }

    fn lines(height: f32, cols: usize) -> Lines {
        Lines { height, cols }
    }

    #[test]
    fn a_list_at_its_top_stays_there() {
        assert_eq!(after_zoom(None, LEN, lines(20.0, 1), lines(56.0, 1), 0.0, VIEW), 0.0);
        assert_eq!(after_zoom(Some(2), LEN, lines(20.0, 1), lines(56.0, 1), 0.0, VIEW), 0.0);
    }

    #[test]
    fn the_cursor_in_sight_keeps_its_height_in_the_view() {
        let (old, new) = (lines(100.0, 8), lines(180.0, 5));
        let scroll = after_zoom(Some(82), LEN, old, new, 900.0, VIEW);
        assert_eq!(new.middle(82) - scroll, old.middle(82) - 900.0);
    }

    #[test]
    fn the_cursor_is_never_pushed_out_of_sight() {
        let scroll = after_zoom(Some(19), LEN, lines(20.0, 1), lines(56.0, 1), 0.0, VIEW);
        assert_eq!(scroll, 20.0 * 56.0 - f64::from(VIEW));
    }

    #[test]
    fn without_a_cursor_in_sight_the_middle_stays() {
        let (old, new) = (lines(20.0, 1), lines(40.0, 1));
        let scroll = after_zoom(Some(0), LEN, old, new, 5000.0, VIEW);
        assert_eq!(new.item_in_middle(scroll, 400.0), 260);
    }

    #[test]
    fn the_end_of_the_list_is_not_passed() {
        let scroll = after_zoom(None, LEN, lines(56.0, 1), lines(20.0, 1), 55_600.0, VIEW);
        assert_eq!(scroll, 20_000.0 - f64::from(VIEW));
    }
}
