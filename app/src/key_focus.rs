//! Which keys belong to the control that has the keyboard focus. The shortcuts of the window hear every key first, so
//! without this a button reached with Tab could not be pressed: Enter would open the selected file instead.

use zelazo::{
    app::{Element, Key, Modifiers, ViewCx},
    ir::{Edges, LayoutStyle, Position, Style, Token, tokens::color},
};

use crate::{
    model::{FileManager, Msg},
    search::Search,
    side_tree::TREE_KEY,
    zoom_strip,
};

/// The files of a pane are one stop of the Tab key.
const PANE: &str = "files-pane";
const DROPDOWN: &str = "-trigger";

pub fn pane_key(ti: usize) -> String {
    format!("t{ti}-{PANE}")
}

impl FileManager {
    /// Whether [`Self::passed_by_tab`] takes effect: not while a popup or a text field has the focus: zelazo takes a press on such a node for one on the keys of an
    /// on-screen keyboard, inside the popup, which then stays open.
    pub(crate) fn tab_passes(&self, cx: &ViewCx) -> bool {
        let popup = self.menu.is_some()
            || self.menu_bar_state.open.is_some()
            || self.dialog.is_some()
            || self.tab().search.as_ref().is_some_and(Search::shows_a_list);
        !popup && !cx.focused().is_some_and(|focused| focused.takes_text)
    }

    /// `element` left out of the stops of the Tab key: a press on it does something, but there is a key for that.
    pub(crate) fn passed_by_tab(&self, cx: &ViewCx, element: Element<Msg>) -> Element<Msg> {
        if self.tab_passes(cx) {
            element.keeps_focus()
        } else {
            element
        }
    }

    /// An item of the pane `ti`: a click hands the focus to the pane, and Tab does not stop at every file.
    pub(crate) fn item_of(&self, cx: &ViewCx, ti: usize, item: Element<Msg>) -> Element<Msg> {
        self.passed_by_tab(cx, item).forward_focus(pane_key(ti))
    }
}

/// The focus ring of the pane `ti` over its files, which cover the one zelazo draws around it.
pub fn ring(cx: &ViewCx, ti: usize) -> Option<Element<Msg>> {
    let layout = LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(0.0),
            bottom: Some(0.0),
            left: Some(0.0),
            right: Some(0.0),
        },
        ..LayoutStyle::default()
    };
    let style = Style {
        border: Some(Token::new(color::FOCUS_RING)),
        ..Style::default()
    };
    cx.shows_focus_on(&pane_key(ti)).then(|| {
        Element::container(format!("t{ti}-files-ring"))
            .layout(layout)
            .style(style)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The files, or nothing in particular.
    Files,
    /// An open menu, wherever the focus was before it: `nav.rs` moves in it.
    Menu,
    /// The folder tree, the only thing here that also moves with the arrows and letters.
    Tree,
    ZoomStrip,
    /// A button, a tab, a place: reached with the Tab key, a click only leaves the files where they were.
    Control,
    /// A closed or open list of choices.
    Dropdown,
}

impl Holder {
    /// `list_open`: the list of the focused dropdown is shown.
    pub fn of(cx: &ViewCx, list_open: bool) -> Self {
        let Some(focused) = cx.focused() else {
            return Self::Files;
        };
        match focused.key {
            TREE_KEY => Self::Tree,
            zoom_strip::STRIP => Self::ZoomStrip,
            key if key.ends_with(PANE) || focused.takes_text => Self::Files,
            key if key.ends_with(DROPDOWN) && (list_open || cx.shows_focus_on(key)) => Self::Dropdown,
            key if cx.shows_focus_on(key) => Self::Control,
            _ => Self::Files,
        }
    }

    /// Whether it is reached with the Tab key and hears [`Self::takes`] alone.
    pub fn is_control(self) -> bool {
        matches!(self, Self::Control | Self::Dropdown)
    }

    pub fn takes(self, key: Key, modifiers: Modifiers) -> bool {
        if modifiers.ctrl || modifiers.alt {
            return false;
        }
        let steps = matches!(key, Key::Up | Key::Down | Key::Home | Key::End);
        let presses = matches!(key, Key::Enter | Key::Space);
        let letter = matches!(key, Key::Char(letter) if letter.is_alphanumeric());
        match self {
            Self::Files | Self::Menu => false,
            Self::ZoomStrip => zoom_strip::takes(key),
            Self::Control => presses,
            Self::Dropdown => presses || steps || letter || key == Key::Escape,
            Self::Tree => {
                let others = matches!(key, Key::Left | Key::Right | Key::PageUp | Key::PageDown);
                presses || letter || others || matches!(key, Key::Up | Key::Down)
            }
        }
    }
}

/// Keys that move among the files: with a control focused they bring the focus back to them.
pub fn moves_among_files(key: Key) -> bool {
    matches!(
        key,
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown
    )
}
