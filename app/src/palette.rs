//! The colors of mykrut, laid over zelazo's built-in themes: grays with a touch of blue under a clear blue accent, the
//! dark ones lighter than zelazo's.

use zelazo::{
    app::Element,
    ir::{
        Edges, Token,
        tokens::{color, short_name},
    },
    theme::{Color, Theme},
};

/// Behind the places and the status line.
pub const SIDEBAR: &str = "color.sidebar";
/// Behind the menu bar, the toolbars and the column headers.
pub const BAR: &str = "color.bar";
/// Every other row of the file list, so a line can be followed across the columns; the rows between are `ROW`.
pub const ROW_ALT: &str = "color.row_alt";
pub const ROW: &str = "color.row";
/// Behind an item of the icon view: clear, and only a quiet gray when selected, where its name has the selection color.
pub const TILE: &str = "color.tile";
/// Between two panes: quiet until the pointer is on it and it can be dragged.
pub const DIVIDER: &str = "color.divider";
/// The corners of the narrow bars of the zoom strip.
pub const STROKE_RADIUS: &str = "radius.stroke";
const STROKE_RADIUS_PX: f32 = 2.0;

const SCROLL_BAR: &str = "scroll_bar";
const SCROLL_BAR_IDLE: &str = "scroll_bar_idle";
const SCROLL_BAR_HOVER: &str = "scroll_bar_hover";
/// The bar widens under the pointer, so it is easy to grab without being heavy at rest.
const SCROLL_BAR_HOVER_PX: f32 = 9.0;

const HOVER: &str = "-hover";
const PRESSED: &str = "-pressed";
const DISABLED: &str = "-disabled";
const SELECTED: &str = "-selected";
const SELECTED_HOVER: &str = "-selected-hover";
const SELECTED_PRESSED: &str = "-selected-pressed";

struct Palette {
    window: Color,
    panel: Color,
    sidebar: Color,
    bar: Color,
    row_alt: Color,
    hover: Color,
    pressed: Color,
    /// Buttons with a fill and the current item of a list without the keyboard's selection.
    raised: Color,
    raised_hover: Color,
    raised_pressed: Color,
    selected: Color,
    selected_hover: Color,
    selected_pressed: Color,
    text: Color,
    text_muted: Color,
    border: Color,
    border_hover: Color,
    divider: Color,
    accent: Color,
    scroll_bar: Color,
    scroll_bar_idle: Color,
}

const DARK: Palette = Palette {
    window: Color::rgb(0x2b, 0x2e, 0x33),
    panel: Color::rgb(0x30, 0x33, 0x38),
    sidebar: Color::rgb(0x25, 0x28, 0x2c),
    bar: Color::rgb(0x39, 0x3d, 0x44),
    row_alt: Color::rgb(0x2b, 0x2e, 0x32),
    hover: Color::rgb(0x40, 0x45, 0x4e),
    pressed: Color::rgb(0x29, 0x2c, 0x31),
    raised: Color::rgb(0x48, 0x4e, 0x58),
    raised_hover: Color::rgb(0x54, 0x5b, 0x67),
    raised_pressed: Color::rgb(0x40, 0x45, 0x4e),
    selected: Color::rgb(0x2a, 0x5f, 0xae),
    selected_hover: Color::rgb(0x31, 0x6a, 0xbb),
    selected_pressed: Color::rgb(0x25, 0x53, 0x97),
    text: Color::rgb(0xec, 0xee, 0xf1),
    text_muted: Color::rgb(0xb1, 0xb7, 0xc0),
    border: Color::rgb(0x4b, 0x51, 0x5b),
    border_hover: Color::rgb(0x6a, 0x72, 0x80),
    divider: Color::rgb(0x3c, 0x41, 0x49),
    accent: Color::rgb(0x4f, 0x9d, 0xf8),
    scroll_bar: Color::rgb(0x8f, 0x97, 0xa3),
    scroll_bar_idle: Color::rgb(0x64, 0x6c, 0x78),
};

const LIGHT: Palette = Palette {
    window: Color::rgb(0xf6, 0xf7, 0xf9),
    panel: Color::rgb(0xff, 0xff, 0xff),
    sidebar: Color::rgb(0xe9, 0xed, 0xf3),
    bar: Color::rgb(0xf8, 0xf9, 0xfb),
    row_alt: Color::rgb(0xf4, 0xf7, 0xfb),
    hover: Color::rgb(0xe3, 0xec, 0xf9),
    pressed: Color::rgb(0xd6, 0xe3, 0xf5),
    raised: Color::rgb(0xdf, 0xe4, 0xeb),
    raised_hover: Color::rgb(0xd3, 0xda, 0xe4),
    raised_pressed: Color::rgb(0xc8, 0xd1, 0xdd),
    selected: Color::rgb(0xbd, 0xd7, 0xff),
    selected_hover: Color::rgb(0xaa, 0xcc, 0xff),
    selected_pressed: Color::rgb(0x98, 0xbf, 0xf8),
    text: Color::rgb(0x1a, 0x1c, 0x1f),
    text_muted: Color::rgb(0x4f, 0x56, 0x61),
    border: Color::rgb(0xcb, 0xd2, 0xdc),
    border_hover: Color::rgb(0xa5, 0xaf, 0xbd),
    divider: Color::rgb(0xdd, 0xe3, 0xeb),
    accent: Color::rgb(0x1a, 0x6f, 0xd8),
    scroll_bar: Color::rgb(0x7b, 0x85, 0x93),
    scroll_bar_idle: Color::rgb(0xb0, 0xb9, 0xc6),
};

/// `theme` (zelazo's dark or light one) in mykrut's colors.
pub fn apply(theme: Theme, dark: bool) -> Theme {
    let palette = if dark { &DARK } else { &LIGHT };
    // first, so the shades that follow the accent are derived from it and the selection below replaces the derived one
    let mut theme = theme.with_accent(palette.accent);
    let mut set = |token: &str, variant: &str, value: Color| {
        theme.color.insert(format!("{}{variant}", short_name(token)), value);
    };
    set(color::BACKGROUND, "", palette.window);
    set(SIDEBAR, "", palette.sidebar);
    set(BAR, "", palette.bar);
    for (row, fill) in [
        (color::SURFACE, palette.panel),
        (ROW, palette.panel),
        (TILE, palette.panel),
        (ROW_ALT, palette.row_alt),
    ] {
        set(row, "", fill);
        set(row, HOVER, palette.hover);
        set(row, PRESSED, palette.pressed);
    }
    set(color::SURFACE, SELECTED, palette.selected);
    set(color::SURFACE, SELECTED_HOVER, palette.selected_hover);
    set(color::SURFACE, SELECTED_PRESSED, palette.selected_pressed);
    set(TILE, SELECTED, palette.hover);
    set(TILE, SELECTED_HOVER, palette.raised);
    set(TILE, SELECTED_PRESSED, palette.raised_pressed);
    set(color::SELECTION, "", palette.selected);
    set(color::SURFACE_VARIANT, "", palette.raised);
    set(color::SURFACE_VARIANT, HOVER, palette.raised_hover);
    set(color::SURFACE_VARIANT, PRESSED, palette.raised_pressed);
    // the built-in themes point these at colors replaced above
    for (token, fill) in [
        (color::ACCENT, palette.raised),
        (color::DANGER, palette.raised),
        (color::SURFACE, palette.window),
        (color::BORDER, palette.raised),
        (color::ON_ACCENT, palette.text_muted),
        (color::ON_DANGER, palette.text_muted),
        (color::ON_SURFACE, palette.text_muted),
    ] {
        set(token, DISABLED, fill);
    }
    set(color::ON_SURFACE, "", palette.text);
    set(color::ON_SURFACE_MUTED, "", palette.text_muted);
    set(color::TEXT_SELECTED, "", palette.text);
    set(color::BORDER, "", palette.border);
    set(color::BORDER, HOVER, palette.border_hover);
    set(DIVIDER, "", palette.divider);
    set(DIVIDER, HOVER, palette.border_hover);
    set(DIVIDER, PRESSED, palette.accent);
    set(SCROLL_BAR, "", palette.scroll_bar);
    set(SCROLL_BAR_IDLE, "", palette.scroll_bar_idle);
    theme
        .radius
        .insert(short_name(STROKE_RADIUS).to_owned(), STROKE_RADIUS_PX);
    theme.space.insert(SCROLL_BAR_HOVER.to_owned(), SCROLL_BAR_HOVER_PX);
    theme
}

/// The fill of a place or a folder of the tree: clear on the sidebar, the current one like a selected file. That is
/// `SURFACE`, whose `-selected` variants also follow the accent color of the desktop.
pub fn sidebar_entry_fill(current: bool) -> Token {
    Token::new(if current { color::SURFACE } else { color::GHOST })
}

/// `element` as a part of the window with a fill of its own, its content `padding` away from the edges.
pub fn surface<Msg>(element: Element<Msg>, fill: &'static str, padding: Edges<f32>) -> Element<Msg> {
    element.map_node(|mut node| {
        node.layout.padding = padding;
        node.style.fill = Some(Token::new(fill));
        node
    })
}

/// `split` (a zelazo split view keyed `key`) with its divider in mykrut's color instead of that of a border.
pub fn quiet_divider<Msg>(split: Element<Msg>, key: &str, tab_passes: bool) -> Element<Msg> {
    let divider = zelazo::ir::NodeKey::joined(key, "-divider");
    split.map_node(|mut node| {
        for child in node.children.iter_mut().filter(|child| child.key == divider) {
            child.style.fill = Some(Token::new(DIVIDER));
            child.keeps_focus = tab_passes;
        }
        node
    })
}

#[cfg(test)]
mod tests {
    use zelazo::{
        ir::tokens::{color, short_name},
        theme::{CONTRAST_PAIRS, Color, Theme},
    };

    use super::{BAR, ROW, ROW_ALT, SIDEBAR};
    use crate::settings_ui::theme_for;

    const TEXT_CONTRAST: f64 = 4.5;

    fn of(theme: &Theme, token: &str) -> Color {
        theme.color[short_name(token)]
    }

    #[test]
    fn text_is_readable_on_every_surface_of_both_themes() {
        for dark in [true, false] {
            let theme = theme_for(dark, 1.0);
            for (text, fill, least) in CONTRAST_PAIRS {
                let contrast = of(&theme, text).contrast(of(&theme, fill));
                assert!(contrast >= least, "dark {dark}: {text} on {fill}: {contrast:.2}");
            }
            for text in [color::ON_SURFACE, color::ON_SURFACE_MUTED] {
                for fill in [SIDEBAR, BAR, ROW, ROW_ALT, color::BACKGROUND, "surface-hover"] {
                    let contrast = of(&theme, text).contrast(of(&theme, fill));
                    assert!(
                        contrast >= TEXT_CONTRAST,
                        "dark {dark}: {text} on {fill}: {contrast:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_dark_theme_is_lighter_than_the_built_in_one() {
        let (ours, stock) = (theme_for(true, 1.0), Theme::dark());
        for token in [color::BACKGROUND, color::SURFACE, color::SURFACE_VARIANT, color::BORDER] {
            let (ours, stock) = (of(&ours, token), of(&stock, token));
            assert!(ours.relative_luminance() > stock.relative_luminance(), "{token}");
        }
    }
}
