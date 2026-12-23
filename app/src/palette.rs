//! The colors of the styles (`palettes.rs`), laid over zelazo's built-in themes.

use zelazo::{
    app::Element,
    ir::{
        Edges, Token,
        tokens::{color, short_name},
    },
    theme::{Color, Theme},
};

use crate::{look::Look, palettes::palette};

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

const BACKDROP: Color = Color::rgba(0, 0, 0, 0x99);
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

pub struct Palette {
    pub window: Color,
    pub panel: Color,
    pub sidebar: Color,
    pub bar: Color,
    pub row_alt: Color,
    pub hover: Color,
    pub pressed: Color,
    /// Buttons with a fill and the current item of a list without the keyboard's selection.
    pub raised: Color,
    pub raised_hover: Color,
    pub raised_pressed: Color,
    pub selected: Color,
    pub selected_hover: Color,
    pub selected_pressed: Color,
    pub text: Color,
    pub text_muted: Color,
    pub border: Color,
    pub border_hover: Color,
    pub divider: Color,
    pub accent: Color,
    pub scroll_bar: Color,
    pub scroll_bar_idle: Color,
}

/// The theme of zelazo closest to `look`, in the colors of that style.
pub fn apply(look: Look, dark: bool) -> Theme {
    let palette = palette(look, dark);
    let theme = look.base(dark);
    let own_ring = theme.color.get(short_name(color::FOCUS_RING)).copied();
    // first, so the shades that follow the accent are derived from it and the selection below replaces the derived one
    let mut theme = theme.with_accent(palette.accent);
    if look.keeps_focus_ring(dark)
        && let Some(ring) = own_ring
    {
        theme.color.insert(short_name(color::FOCUS_RING).to_owned(), ring);
    }
    if dark {
        // what a dialog dims the window with; the glow of neon and the clear shadow of high contrast are no backdrop
        theme.color.insert(short_name(color::SHADOW).to_owned(), BACKDROP);
    }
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
    use crate::{look::Look, settings_ui::theme_for};

    const TEXT_CONTRAST: f64 = 4.5;
    const MUTED_ON_SELECTED: f64 = 3.0;

    fn of(theme: &Theme, token: &str) -> Color {
        theme.color[short_name(token)]
    }

    #[test]
    fn text_is_readable_on_every_surface_of_every_style() {
        for (look, dark) in Look::ALL.into_iter().flat_map(|look| [(look, true), (look, false)]) {
            let theme = theme_for(look, dark, 1.0);
            for (text, fill, least) in CONTRAST_PAIRS {
                let contrast = of(&theme, text).contrast(of(&theme, fill));
                assert!(
                    contrast >= least,
                    "{look:?}, dark {dark}: {text} on {fill}: {contrast:.2}"
                );
            }
            for (text, least) in [
                (color::ON_SURFACE, TEXT_CONTRAST),
                (color::ON_SURFACE_MUTED, MUTED_ON_SELECTED),
            ] {
                let contrast = of(&theme, text).contrast(of(&theme, "surface-selected"));
                assert!(
                    contrast >= least,
                    "{look:?}, dark {dark}: {text} on a selected row: {contrast:.2}"
                );
            }
            for text in [color::ON_SURFACE, color::ON_SURFACE_MUTED] {
                for fill in [SIDEBAR, BAR, ROW, ROW_ALT, color::BACKGROUND, "surface-hover"] {
                    let contrast = of(&theme, text).contrast(of(&theme, fill));
                    assert!(
                        contrast >= TEXT_CONTRAST,
                        "{look:?}, dark {dark}: {text} on {fill}: {contrast:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn high_contrast_deserves_its_name() {
        const MUCH: f64 = 7.0;
        for dark in [true, false] {
            let theme = theme_for(Look::Contrast, dark, 1.0);
            for text in [color::ON_SURFACE, color::ON_SURFACE_MUTED, color::BORDER] {
                for fill in [SIDEBAR, BAR, ROW, ROW_ALT, color::BACKGROUND] {
                    let contrast = of(&theme, text).contrast(of(&theme, fill));
                    assert!(contrast >= MUCH, "dark {dark}: {text} on {fill}: {contrast:.2}");
                }
            }
        }
    }

    #[test]
    fn the_dark_theme_is_lighter_than_the_built_in_one() {
        let (ours, stock) = (theme_for(Look::Mykrut, true, 1.0), Theme::dark());
        for token in [color::BACKGROUND, color::SURFACE, color::SURFACE_VARIANT, color::BORDER] {
            let (ours, stock) = (of(&ours, token), of(&stock, token));
            assert!(ours.relative_luminance() > stock.relative_luminance(), "{token}");
        }
    }
}
