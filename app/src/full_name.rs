//! The whole name of an item whose name is cut in the list or the grid, over the items next to it once the pointer has
//! rested on it.

use std::num::NonZeroU8;

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Anchor, AnchorSide, Dimension, Edges, FlexDirection, Layer, LayoutStyle, Role, Room, Size, Style, TextAlign,
        TextOverflow, Token,
        tokens::{color, elevation, radius},
    },
    widgets::TOOLTIP_DELAY_MS,
};

use crate::{
    format_util::display_name,
    model::{FileManager, Msg},
};

/// A longer name breaks into lines.
const MAX_WIDTH: f32 = 420.0;
/// The width of a word after which it is broken: a line less the padding.
const MAX_WORD: f32 = 390.0;
const GAP: f32 = 2.0;
/// A laid out label is rounded to whole pixels, so one that got what its text needs may say less.
const ROUNDING: f32 = 1.0;

/// About how wide a letter of the interface font is, on the wide side: enough to say where a name ends in every visible
/// row without measuring them all.
fn letter_width(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' => 4.5,
        'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' => 6.0,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 14.0,
        c if c.is_uppercase() || c == '_' => 10.0,
        '\u{1100}'.. => 15.5,
        _ => 9.0,
    }
}

/// About how wide `name` is in one line of the usual text size.
pub fn name_width(name: &str) -> f32 {
    name.chars().map(letter_width).sum()
}

/// `name` with line breaks inside the words too long for a line: the text breaks only between words by itself.
fn breakable(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut word = 0.0;
    for c in name.chars() {
        word = if c == ' ' { 0.0 } else { word + letter_width(c) };
        if word > MAX_WORD {
            out.push('\n');
            word = letter_width(c);
        }
        out.push(c);
    }
    out
}

/// Whether `name` written in `style` is cut in `lines` lines of `width`: one line more would show more of it.
fn is_cut(cx: &ViewCx, name: &str, width: f32, lines: NonZeroU8, style: &Style) -> bool {
    let size = |overflow: TextOverflow, room: Room| {
        let text: Element<Msg> = Element::text("measured", name).style(style.clone().text_overflow(overflow));
        cx.measure(&text, room)
    };
    if lines == NonZeroU8::MIN {
        return size(TextOverflow::Clip, Room::Unlimited).is_some_and(|whole| whole.width > width + ROUNDING);
    }
    let height =
        |lines| size(TextOverflow::EllipsisAfter(lines), Room::Width(width + ROUNDING)).map(|size| size.height);
    height(lines.saturating_add(1))
        .zip(height(lines))
        .is_some_and(|(more, shown)| more > shown)
}

impl FileManager {
    /// The name in whole for the row or cell `key`, which has `room` for its width; `None` while the pointer is
    /// elsewhere, something else is open or the name is not cut. `room` is asked only under the pointer: a view that reads the
    /// size of every cell is built twice whenever one of them changes. `style` is the text style of the label.
    pub(crate) fn full_name(
        &self,
        cx: &ViewCx,
        key: &str,
        room: impl FnOnce() -> Option<f32>,
        name: &str,
        lines: NonZeroU8,
        style: &Style,
    ) -> Option<Element<Msg>> {
        let busy = self.menu.is_some() || self.dialog.is_some() || self.band.is_some() || self.drag_ghost.is_some();
        if busy || !cx.hovered_for(key, TOOLTIP_DELAY_MS) {
            return None;
        }
        let name = display_name(name);
        if !is_cut(cx, &name, room()?, lines, style) {
            return None;
        }
        let width = name_width(&name);
        let text = Element::text(format!("{key}-full-text"), breakable(&name)).style(Style::default().text_align(
            if width > MAX_WIDTH {
                TextAlign::Start
            } else {
                TextAlign::Center
            },
        ));
        let mut style = Style {
            fill: Some(Token::new(color::SURFACE_VARIANT)),
            border: Some(Token::new(color::BORDER)),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        };
        style.effects.elevation = Some(Token::new(elevation::LOW));
        Some(
            Element::new(format!("{key}-full"), Role::Tooltip)
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    max_size: Size {
                        width: Dimension::Px(MAX_WIDTH),
                        height: Dimension::Auto,
                    },
                    padding: Edges::symmetric(cx.space(Space::Xs), cx.space(Space::Sm)),
                    ..LayoutStyle::default()
                })
                .style(style)
                // after the layout, which would put it back into the row and squeeze the name
                .layer(Layer::Tooltip)
                .anchored(Anchor::new(AnchorSide::Bottom).gap(GAP).fit())
                .child(text),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_word_longer_than_a_line_is_broken() {
        let words = "summer holidays ".repeat(20);
        assert_eq!(breakable(&words), words);
        let word = format!("a {}", "x".repeat(100));
        let lines: Vec<String> = breakable(&word).lines().map(str::to_owned).collect();
        assert_eq!(lines.concat(), word);
        assert_eq!(lines.len(), 3, "{lines:?}");
    }
}
