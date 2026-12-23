//! Where a press on a row or a cell takes hold of the item, so a drag moves the file: its icon and its name. Beside them
//! a drag of an item that is not selected draws a rubber band, as in Nemo and Nautilus.

use crate::full_name::name_width;

/// Height of a line of the interface font.
const LINE_PX: f32 = 20.0;

/// Left, top, right and bottom inside the pressed node.
type Area = (f32, f32, f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grab {
    icon: Area,
    name: Area,
}

impl Grab {
    /// An icon and a name in one line as tall as the node; `icon` is where the icon starts and `name` where the name
    /// does, which ends at `end` at the latest.
    pub fn line(icon: f32, name: f32, text: &str, zoom: f32, end: f32) -> Self {
        let right = (name + name_width(text) * zoom).min(end.max(name));
        Self {
            icon: (icon, 0.0, name, f32::MAX),
            name: (name, 0.0, right, f32::MAX),
        }
    }

    /// A picture `picture` wide and high at the bottom of a square of `side`, which starts `pad` from the edges of the
    /// node, and a centered name of at most `lines` lines that starts `gap` below the square.
    pub fn tile(pad: f32, side: f32, picture: f32, gap: f32, text: &str, lines: u8) -> Self {
        let middle = pad + side / 2.0;
        let bottom = pad + side;
        let width = name_width(text);
        let half = width.min(side) / 2.0;
        let used = (width / side).ceil().clamp(1.0, f32::from(lines));
        Self {
            icon: (middle - picture / 2.0, bottom - picture, middle + picture / 2.0, bottom),
            name: (middle - half, bottom, middle + half, bottom + gap + used * LINE_PX),
        }
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        [self.icon, self.name]
            .iter()
            .any(|&(left, top, right, bottom)| (left..right).contains(&x) && (top..bottom).contains(&y))
    }
}

#[cfg(test)]
mod tests {
    use super::Grab;

    #[test]
    fn a_row_is_held_by_its_icon_and_name_only() {
        let row = Grab::line(8.0, 36.0, "aaaa", 1.0, 300.0);
        assert!(!row.holds(4.0, 10.0), "the edge");
        assert!(row.holds(10.0, 10.0) && row.holds(60.0, 10.0));
        assert!(!row.holds(120.0, 10.0), "beside a short name");
        let long = Grab::line(8.0, 36.0, &"a".repeat(200), 1.0, 300.0);
        assert!(long.holds(299.0, 1.0) && !long.holds(301.0, 1.0), "the next column");
    }

    #[test]
    fn a_tile_is_held_by_its_picture_and_name_only() {
        let tile = Grab::tile(8.0, 100.0, 60.0, 8.0, "aaaa", 2);
        assert!(
            !tile.holds(10.0, 100.0) && !tile.holds(58.0, 20.0),
            "around the picture"
        );
        assert!(tile.holds(58.0, 80.0));
        assert!(tile.holds(58.0, 120.0));
        assert!(!tile.holds(20.0, 120.0), "beside a short name");
        assert!(!tile.holds(58.0, 145.0), "below a name of one line");
    }
}
