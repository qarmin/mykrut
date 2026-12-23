//! What every text field of the window has: the keys that edit its text stay with it, and the right button opens a menu
//! to cut, copy, paste and select all.

use zelazo::{
    app::{Element, Key, Modifiers, Task, ViewCx},
    ir::Layer,
    widgets::{TextAction, TextMenuInput, text_menu_labeled, with_text_menu},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
};

const MENU_KEY: &str = "text-menu";

/// Whether the key does something in a focused text field, so the window must not take it as a shortcut: Ctrl+V pastes
/// text there and no files.
pub fn edits_text(key: Key, modifiers: Modifiers) -> bool {
    let (command, other) = (modifiers.ctrl, modifiers.alt || modifiers.meta);
    match key {
        Key::Char('a' | 'c' | 'v' | 'x' | 'y' | 'z') if command => !other,
        Key::Backspace | Key::Delete | Key::Insert | Key::Left | Key::Right | Key::Home | Key::End => !other,
        Key::Char(_) | Key::Space | Key::Enter | Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
            !command && !other
        }
        _ => false,
    }
}

/// Focuses the field with its `text` selected, so typing replaces it.
pub fn focus_selected(key: String, text: &str) -> Task<Msg> {
    let end = text.chars().count();
    Task::batch([Task::focus(key.clone()), Task::select_text(key, 0, end)])
}

/// Focuses the field with the caret behind its `text`, so typing goes on with it.
pub fn focus_at_end(key: String, text: &str) -> Task<Msg> {
    let end = text.chars().count();
    Task::batch([Task::focus(key.clone()), Task::select_text(key, end, end)])
}

pub trait FieldMenu {
    /// The menu of a text field under the right button.
    #[must_use]
    fn with_menu(self) -> Self;
}

impl FieldMenu for Element<Msg> {
    fn with_menu(self) -> Self {
        with_text_menu(self, Msg::TextMenu)
    }
}

impl FileManager {
    pub(crate) fn field_menu(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let label = |action: TextAction| {
            tr(match action {
                TextAction::Cut => "Cut",
                TextAction::Copy => "Copy",
                TextAction::Paste => "Paste",
                TextAction::SelectAll => "Select all",
            })
            .to_owned()
        };
        let menu = text_menu_labeled(cx, MENU_KEY, &self.text_menu, label, Msg::TextMenu)?;
        // the field keeps the focus, so its popover or dialog would hear Escape instead of the menu (EXTERNAL_DEPS.md)
        let menu = menu.on_shortcut(|key, _| (key == Key::Escape).then_some(Msg::TextMenu(TextMenuInput::Close)));
        // a popup lies under the dialog whose field opened it
        Some(menu.layer(Layer::Modal))
    }

    /// A press in the menu lies outside the popover whose field opened it and must not close it.
    pub(crate) fn field_menu_open(&self) -> bool {
        self.text_menu.open.is_some()
    }

    pub(crate) fn apply_field_menu(&mut self, input: TextMenuInput) -> Task<Msg> {
        self.text_menu.apply(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_keeps_the_keys_of_editing_and_leaves_the_others_to_the_window() {
        const ALT: Modifiers = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        for letter in ['a', 'c', 'v', 'x', 'y', 'z'] {
            assert!(edits_text(Key::Char(letter), Modifiers::CTRL), "Ctrl+{letter}");
        }
        for key in [Key::Left, Key::Right, Key::Backspace, Key::Delete] {
            assert!(edits_text(key, Modifiers::NONE) && edits_text(key, Modifiers::CTRL));
            assert!(!edits_text(key, ALT), "Alt+Left goes back");
        }
        for letter in ['t', 'w', 'l', 'f'] {
            assert!(edits_text(Key::Char(letter), Modifiers::NONE));
            assert!(!edits_text(Key::Char(letter), Modifiers::CTRL));
        }
        assert!(!edits_text(Key::PageDown, Modifiers::CTRL), "the next tab");
        assert!(!edits_text(Key::Escape, Modifiers::NONE));
        assert!(!edits_text(Key::F(2), Modifiers::NONE));
    }
}
