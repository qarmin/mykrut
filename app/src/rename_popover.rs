//! Renaming one item in a popover under its row or cell, like Nautilus, instead of a dialog in the middle of the
//! window. The modal dialog stays for an item that is not on screen (the list scrolls to it first).

use zelazo::{
    app::{Element, Key, Space, Task, ViewCx},
    ir::{Anchor, AnchorSide, Dimension, Layer, LayoutStyle, Token, tokens::elevation},
    widgets::{ElementExt, button, card, muted, row, text_input},
};

use crate::{
    dialogs::{NAME_FIELD, NameHint},
    i18n::tr,
    model::{Dialog, FileManager, Msg},
    text_fields::FieldMenu,
    view::fill,
};

const ANCHOR_KEY: &str = "rename-popover-anchor";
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

    /// `item` (row or cell `index` of pane `ti`), with the popover under it while it is being renamed. The popover is
    /// a sibling of the item, not its child: inside a selected node every surface takes the color of the selection.
    pub(crate) fn with_rename_popover(
        &self,
        cx: &ViewCx,
        (ti, index): (usize, usize),
        is_dir: bool,
        item: Element<Msg>,
    ) -> Element<Msg> {
        if self.rename_anchor() != Some((ti, index)) {
            return item;
        }
        let mut place = LayoutStyle::default();
        let item = item.map_node(|mut node| {
            place = LayoutStyle {
                size: node.layout.size,
                margin: std::mem::take(&mut node.layout.margin),
                shrink: node.layout.shrink,
                ..LayoutStyle::default()
            };
            node
        });
        Element::container(ANCHOR_KEY)
            .layout(place)
            .with_children([item, self.rename_popover(cx, is_dir)])
    }

    /// The popover anchored to the node it is a child of.
    fn rename_popover(&self, cx: &ViewCx, is_dir: bool) -> Element<Msg> {
        let hint = self.dialog.as_ref().and_then(|d| self.name_hint(d));
        let field = text_input(cx, NAME_FIELD, tr("Name"), self.dialog_text.clone())
            .build()
            .with_menu(cx)
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk)
            // Tab stays with the focused field (it does not bubble), so the field itself takes it.
            .on_key(|key, modifiers| (key == Key::Tab && !modifiers.ctrl).then_some(Msg::RenameStep(!modifiers.shift)));
        let line = row(
            cx,
            "rename-popover-line",
            Space::Sm,
            [fill(field), {
                let ok = button(cx, "dialog-ok", tr("Rename")).primary();
                if hint.is_some_and(NameHint::blocks) {
                    ok.disabled(true).build()
                } else {
                    ok.on_press(Msg::DialogOk)
                }
            }],
        );
        let title = if is_dir { tr("Rename folder") } else { tr("Rename file") };
        let mut body = vec![muted("rename-popover-title", title.to_owned()), line];
        body.extend(hint.map(|hint| muted("dialog-name-hint", hint.text().to_owned())));
        let popover = card(cx, POPOVER_KEY, body)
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
            .on_key(|key, _| (key == Key::Escape).then_some(Msg::DialogCancel));
        if self.field_menu_open() {
            popover
        } else {
            popover.on_press_outside(Msg::DialogCancel)
        }
    }

    /// Renames the item (when its name changed) and opens the rename of the next or previous one in the folder, as
    /// Dolphin does on Tab; a name that cannot be used stays in the field with its error.
    pub(crate) fn rename_step(&mut self, forward: bool) -> Task<Msg> {
        let Some(Dialog::Rename(path)) = self.dialog.clone() else {
            return Task::none();
        };
        let tab = self.tab();
        let Some(row) = tab.entries().position(|e| e.path == path) else {
            return Task::none();
        };
        let name = self.dialog_text.trim();
        let unchanged = path
            .file_name()
            .is_some_and(|old| old.to_string_lossy() == self.dialog_text);
        if !unchanged && let Err(e) = mykrut_core::validate_name(name) {
            self.error = Some(crate::errors::file_op(&e));
            return Task::none();
        }
        if !unchanged && self.name_hint(&Dialog::Rename(path)).is_some_and(NameHint::blocks) {
            return Task::none();
        }
        let next = if forward {
            row.checked_add(1)
        } else {
            row.checked_sub(1)
        }
        .filter(|&n| n < tab.len());
        let confirm = if unchanged {
            self.dialog = None;
            Task::none()
        } else {
            self.apply(Msg::DialogOk)
        };
        let Some(next) = next else {
            return confirm;
        };
        self.tab_mut().select_row_keyboard(next, false);
        Task::batch([confirm, self.apply(Msg::StartRename)])
    }
}
