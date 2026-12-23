//! The order of the list columns: a header dragged onto another one takes its place, as in Nemo and Nautilus, and the
//! header menu goes back to the default columns.

use zelazo::app::{DragMove, Element, Space, Task, ViewCx};

use crate::{
    columns::{self, Column},
    list_view::GRAB_WIDTH,
    model::{FileManager, Msg},
    settings::PersistedSettings,
};

pub type Order = [Column; columns::COUNT];

/// A header held by the pointer: `onto` is the column whose place it would take now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnDrag {
    pub column: Column,
    pub onto: Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnMsg {
    Dragged(ColumnDrag),
    Dropped(ColumnDrag),
    /// The default columns, their widths and order.
    Reset,
}

/// The order in the settings file: unknown and repeated entries are skipped, columns it does not name (added since it
/// was written) follow in the default order.
pub fn order_in(settings: &PersistedSettings) -> Order {
    let saved = settings
        .col_order
        .iter()
        .filter_map(|&i| Column::BY_INDEX.get(usize::from(i)).copied());
    let mut order: Vec<Column> = Vec::with_capacity(columns::COUNT);
    for column in saved.chain(Column::ALL) {
        if !order.contains(&column) {
            order.push(column);
        }
    }
    Order::try_from(order).unwrap_or(Column::ALL)
}

pub fn saved_order(order: &Order) -> Vec<u8> {
    order.iter().map(|c| c.index() as u8).collect()
}

/// `order` with the dragged column at the place of the one it was dropped onto; those between move over by one.
fn moved(order: Order, drag: ColumnDrag) -> Order {
    let place = |column: Column| order.iter().position(|c| *c == column);
    let (Some(from), Some(to)) = (place(drag.column), place(drag.onto)) else {
        return order;
    };
    let mut order = order;
    let (low, high) = (from.min(to), from.max(to));
    if let Some(between) = order.get_mut(low..=high) {
        if from < to {
            between.rotate_left(1);
        } else {
            between.rotate_right(1);
        }
    }
    order
}

/// The column under `x`, measured from the left edge of `from`; before the first column is the first, past the last the
/// last.
fn column_at(spans: &[(Column, f32)], gap: f32, from: Column, x: f32) -> Column {
    let start: f32 = spans
        .iter()
        .take_while(|(column, _)| *column != from)
        .map(|(_, width)| width + gap)
        .sum();
    let mut end = 0.0;
    for (column, width) in spans {
        end += width + gap;
        if start + x < end {
            return *column;
        }
    }
    spans.last().map_or(from, |(column, _)| *column)
}

impl FileManager {
    /// The header `cell` of `column` with the drag handlers, marked while another column would land on it.
    pub(crate) fn movable_header(&self, cx: &ViewCx, column: Column, cell: Element<Msg>) -> Element<Msg> {
        let zoom = self.list_zoom();
        let spans: Vec<(Column, f32)> = self
            .visible_columns()
            .into_iter()
            .map(|c| (c, self.column_width(c) * zoom))
            .collect();
        if spans.len() < 2 {
            return cell;
        }
        let gap = cx.space(Space::Xs);
        let landing = self.column_drag.is_some_and(|d| d.onto == column && d.column != column);
        // the cell starts after the grab handle
        let drag_to = move |d: DragMove| ColumnDrag {
            column,
            onto: column_at(&spans, gap, column, d.x + GRAB_WIDTH),
        };
        let drop_to = drag_to.clone();
        crate::place_drop::landing_border(cell, landing)
            .on_drag(move |d: DragMove| Msg::Columns(ColumnMsg::Dragged(drag_to(d))))
            .on_drop(move |d: DragMove| Msg::Columns(ColumnMsg::Dropped(drop_to(d))))
    }

    pub(crate) fn apply_columns(&mut self, msg: ColumnMsg) -> Task<Msg> {
        match msg {
            ColumnMsg::Dragged(drag) => self.column_drag = Some(drag),
            ColumnMsg::Dropped(drag) => {
                self.column_drag = None;
                if drag.column != drag.onto {
                    self.column_order = moved(self.column_order, drag);
                    self.persist();
                }
            }
            ColumnMsg::Reset => {
                let defaults = PersistedSettings::default();
                self.columns = columns::shown_in(&defaults);
                self.col_widths = columns::widths_in(&defaults);
                self.column_order = Column::ALL;
                self.persist();
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_takes_the_place_of_the_one_it_is_dropped_onto() {
        let to = |column, onto| moved(Column::ALL, ColumnDrag { column, onto });
        assert_eq!(
            to(Column::Size, Column::Created)[..4],
            [Column::Modified, Column::Created, Column::Size, Column::Accessed]
        );
        assert_eq!(
            to(Column::Accessed, Column::Size)[..4],
            [Column::Accessed, Column::Size, Column::Modified, Column::Created]
        );
        assert_eq!(to(Column::Size, Column::Size), Column::ALL);
    }

    #[test]
    fn the_pointer_finds_the_column_under_it() {
        let spans = [(Column::Size, 90.0), (Column::Modified, 150.0), (Column::Kind, 140.0)];
        let at = |from, x| column_at(&spans, 4.0, from, x);
        assert_eq!(at(Column::Size, 40.0), Column::Size);
        assert_eq!(at(Column::Size, 100.0), Column::Modified);
        assert_eq!(at(Column::Modified, -10.0), Column::Size);
        assert_eq!(at(Column::Modified, -400.0), Column::Size, "over the name column");
        assert_eq!(at(Column::Modified, 160.0), Column::Kind);
        assert_eq!(at(Column::Modified, 900.0), Column::Kind);
    }

    #[test]
    fn a_damaged_or_older_order_is_completed() {
        let read = |col_order: Vec<u8>| {
            order_in(&PersistedSettings {
                col_order,
                ..PersistedSettings::default()
            })
        };
        assert_eq!(read(Vec::new()), Column::ALL);
        let kind = Column::Kind.index() as u8;
        let order = read(vec![kind, 200, kind]);
        assert_eq!(order[..3], [Column::Kind, Column::Size, Column::Modified]);
        assert_eq!(read(saved_order(&order)), order);
    }
}
