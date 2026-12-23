//! The name typed to jump to an item, shown in a chip at the bottom right of the files pane while it is typed, as
//! Nemo's interactive search shows it; it turns to the danger color when no item starts with it.

use zelazo::{
    app::{Element, Task},
    ir::{Edges, Layer, LayoutStyle, Position, Style, Token, tokens::color},
};

use crate::{
    model::{FileManager, Msg},
    tab::TYPEAHEAD_RESET,
};

const TIMER: &str = "type-ahead";
const CHIP_INSET: f32 = 12.0;
const CHIP_PAD_X: f32 = 10.0;
const CHIP_PAD_Y: f32 = 4.0;

/// Hides the chip once typing pauses; every key restarts the wait (a named timer replaces the one still waiting).
pub fn hide_later() -> Task<Msg> {
    Task::timer(TIMER, TYPEAHEAD_RESET, Msg::TypeAheadDone)
}

impl FileManager {
    /// Backspace while a name is typed corrects it instead of leaving the folder.
    pub(crate) fn untype(&mut self) -> Task<Msg> {
        self.tab_mut().type_ahead_back();
        hide_later()
    }

    pub(crate) fn type_ahead_done(&mut self) {
        for tab in &mut self.tabs {
            tab.type_ahead = None;
        }
    }

    /// The chip with the typed name over pane `ti`, while a name is typed there.
    pub(crate) fn type_ahead_chip(&self, ti: usize) -> Option<Element<Msg>> {
        let typed = self.tab_at(ti).type_ahead.as_ref().filter(|_| ti == self.active)?;
        let edge = if typed.found { color::ACCENT } else { color::DANGER };
        Some(
            Element::container(format!("t{ti}-type-ahead"))
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: None,
                        left: None,
                        right: Some(CHIP_INSET),
                        bottom: Some(CHIP_INSET),
                    },
                    padding: Edges::symmetric(CHIP_PAD_Y, CHIP_PAD_X),
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(Token::new(color::SURFACE_VARIANT)),
                    border: Some(Token::new(edge)),
                    radius: Some(Token::new(zelazo::ir::tokens::radius::SM)),
                    ..Style::default()
                })
                .layer(Layer::Popup)
                .child(Element::text(format!("t{ti}-type-ahead-text"), typed.buffer.clone())),
        )
    }
}
