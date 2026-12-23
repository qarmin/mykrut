//! The whole name of an item whose name is cut in the list or the grid, over the items next to it once the pointer has
//! rested on it.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Anchor, AnchorSide, Dimension, Edges, FlexDirection, Layer, LayoutStyle, Role, Size, Style, TextAlign, Token,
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
/// How much of its lines a wrapped name fills for sure: a line may end early before a long word.
const WRAPPED_FILL: f32 = 0.85;

/// About how wide a letter of the interface font is; the view cannot measure text, and a name shown whole though it
/// was not cut does no harm, so the guesses are on the wide side.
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

/// Whether `name` is probably cut in `lines` lines of `width` at the text size `zoom` times the usual one.
fn is_cut(name: &str, width: f32, lines: u8, zoom: f32) -> bool {
    let needed = name_width(name) * zoom;
    let fill = if lines > 1 { WRAPPED_FILL } else { 1.0 };
    needed > width * f32::from(lines) * fill
}

impl FileManager {
    /// The name in whole for the row or cell `key`, which shows it in the node `label`; `None` while the pointer is
    /// elsewhere, something else is open or the name is not cut.
    pub(crate) fn full_name(
        &self,
        cx: &ViewCx,
        key: &str,
        label: &str,
        name: &str,
        lines: u8,
        zoom: f32,
    ) -> Option<Element<Msg>> {
        let busy = self.menu.is_some() || self.dialog.is_some() || self.band.is_some() || self.drag_ghost.is_some();
        if busy || !cx.hovered_for(key, TOOLTIP_DELAY_MS) {
            return None;
        }
        let name = display_name(name);
        if !is_cut(&name, cx.size(label)?.width, lines, zoom) {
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

    #[test]
    fn a_long_name_is_cut_sooner_in_one_line_and_at_a_larger_text() {
        let name = "Invoice 2025-12 for the summer house.pdf";
        assert!(!is_cut(name, 400.0, 1, 1.0));
        assert!(is_cut(name, 400.0, 1, 1.6));
        assert!(is_cut(name, 200.0, 1, 1.0));
        assert!(!is_cut(name, 220.0, 2, 1.0));
        assert!(is_cut(name, 140.0, 2, 1.0));
    }
}
