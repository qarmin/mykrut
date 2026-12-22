//! Renaming one item in a popover under its row or cell, like Nautilus, instead of a dialog in the middle of the
//! window. The modal dialog stays for an item that is not on screen (the list scrolls to it first).

use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{Anchor, AnchorSide, Dimension, Layer, Token, tokens::elevation},
    widgets::{ElementExt, button, card, muted, row, text_input},
};

use crate::{
    dialogs::{NAME_FIELD, name_hint},
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    view::fill,
};

const POPOVER_KEY: &str = "rename-popover";
const POPOVER_WIDTH: f32 = 340.0;
const POPOVER_GAP: f32 = 2.0;

impl FileManager {
    /// The pane and row (list) or item (grid) of the item being renamed, when it is built on screen.
    pub(crate) fn rename_anchor(&self) -> Option<(usize, usize)> {
        let Some(Dialog::Rename(path)) = &self.dialog else {
            return None;
        };
        let tab = self.tab();
        let index = tab.entries().position(|e| &e.path == path)?;
        tab.visible.contains(&index).then_some((self.active, index))
    }

    /// The popover anchored to the row or cell it is a child of.
    pub(crate) fn rename_popover(&self, cx: &ViewCx, is_dir: bool) -> Element<Msg> {
        let field = text_input(cx, NAME_FIELD, tr("Name"), self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let line = row(
            cx,
            "rename-popover-line",
            Space::Sm,
            [
                fill(field),
                button(cx, "dialog-ok", tr("Rename")).primary().on_press(Msg::DialogOk),
            ],
        );
        let title = if is_dir { tr("Rename folder") } else { tr("Rename file") };
        let mut body = vec![muted("rename-popover-title", title.to_owned()), line];
        body.extend(name_hint(&self.dialog_text).map(|hint| muted("dialog-name-hint", hint.to_owned())));
        card(cx, POPOVER_KEY, body)
            .named(title.to_owned())
            .layer(Layer::Popup)
            .anchored(Anchor::new(AnchorSide::Bottom).gap(POPOVER_GAP).fit())
            .map_node(|mut n| {
                n.layout.size.width = Dimension::Px(POPOVER_WIDTH);
                n.layout.gap = cx.space(Space::Sm);
                n.layout.padding = zelazo::ir::Edges::all(cx.space(Space::Md));
                n.style.effects.elevation = Some(Token::new(elevation::HIGH));
                n
            })
            .on_key(|key, _| (key == Key::Escape).then_some(Msg::DialogCancel))
            .on_press_outside(Msg::DialogCancel)
    }
}
