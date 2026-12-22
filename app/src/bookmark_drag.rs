//! Bookmarks reorder by dragging their rows in the sidebar, as in Nemo and Nautilus: the row under the pointer gets
//! the landing border and the release puts the dragged bookmark at its place.

use zelazo::app::{DragMove, Element, Space, Task, ViewCx};

use crate::model::{FileManager, Msg};

/// Sidebar key index of the first bookmark row (`place-1000`, `place-1001`, ...).
pub const FIRST_BOOKMARK_PLACE: usize = 1000;

/// A bookmark row held by the pointer: `to` is the row it would land on now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookmarkDrag {
    pub from: usize,
    pub to: usize,
}

/// The row whose span holds `y`, measured from the top of row `from` (where `DragMove` counts from); above the first
/// row is the first, below the last the last.
fn row_at(spans: &[(f32, f32)], from: usize, y: f32) -> usize {
    let y = spans.get(from).map_or(0.0, |s| s.0) + y;
    spans
        .iter()
        .position(|&(start, height)| y < start + height)
        .unwrap_or_else(|| spans.len().saturating_sub(1))
}

impl FileManager {
    /// Where each bookmark row starts below the first one and how tall it is, from the last layout.
    fn bookmark_spans(&self, cx: &ViewCx) -> Vec<(f32, f32)> {
        let gap = cx.space(Space::Xs);
        let mut y = 0.0;
        (0..self.bookmarks.entries.len())
            .map(|i| {
                let height = cx
                    .size(&format!("place-{}", FIRST_BOOKMARK_PLACE + i))
                    .map_or(0.0, |s| s.height);
                let span = (y, height);
                y += height + gap;
                span
            })
            .collect()
    }

    /// Bookmark row `i` with the drag handlers; `landing` when another bookmark is dragged onto it.
    pub(crate) fn draggable_bookmark(&self, cx: &ViewCx, i: usize, row: Element<Msg>) -> Element<Msg> {
        if self.bookmarks.entries.len() < 2 {
            return row;
        }
        let landing = self.bookmark_drag.is_some_and(|d| d.to == i && d.from != i);
        let spans = self.bookmark_spans(cx);
        let drop_spans = spans.clone();
        crate::place_drop::landing_border(row, landing)
            .on_drag(move |d: DragMove| Msg::BookmarkDragged {
                from: i,
                to: row_at(&spans, i, d.y),
            })
            .on_drop(move |d: DragMove| Msg::BookmarkDropped {
                from: i,
                to: row_at(&drop_spans, i, d.y),
            })
    }

    pub(crate) fn apply_bookmark_drag(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::BookmarkDragged { from, to } => self.bookmark_drag = Some(BookmarkDrag { from, to }),
            Msg::BookmarkDropped { from, to } => {
                self.bookmark_drag = None;
                if self.bookmarks.move_to(from, to) {
                    self.save_bookmarks();
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::row_at;

    #[test]
    fn a_dragged_row_lands_on_the_row_under_the_pointer() {
        let spans = [(0.0, 30.0), (34.0, 30.0), (68.0, 30.0)];
        assert_eq!(row_at(&spans, 0, 10.0), 0);
        assert_eq!(row_at(&spans, 0, 40.0), 1);
        assert_eq!(row_at(&spans, 2, -30.0), 1);
        assert_eq!(row_at(&spans, 2, -200.0), 0);
        assert_eq!(row_at(&spans, 0, 500.0), 2);
    }
}
