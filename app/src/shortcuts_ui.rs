//! The Shortcuts page of the settings: every menu bar command with its keys, changed by pressing new ones, written to
//! `shortcuts.toml` (keymap.rs).

use zelazo::{
    app::{Element, Key, KeyChord, Modifiers, Space, Task, ViewCx},
    ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size},
    widgets::{button, label, muted, row},
};

use crate::{
    command::Command,
    i18n::{tr, trf},
    model::{FileManager, Msg},
};

const LIST_KEY: &str = "set-keys";
const LIST_HEIGHT: f32 = 404.0;
const KEYS_WIDTH: f32 = 130.0;
const NO_KEYS: &str = "-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeysMsg {
    /// Waits for the next key chord, which becomes the command's shortcut.
    Capture(Command),
    Cancel,
    /// Back to the built-in keys.
    Reset(Command),
    /// A key pressed while the settings wait for a shortcut.
    Pressed(Key, Modifiers),
}

#[derive(Debug, Default)]
pub struct ShortcutEdit {
    pub capturing: Option<Command>,
    /// What the last change did, shown above the list.
    note: Option<String>,
}

/// The name of a command in the list; the menu words some entries after the state, which would read oddly here.
fn name(command: Command, app: &FileManager) -> String {
    match command {
        Command::Undo => tr("Undo").to_owned(),
        Command::Redo => tr("Redo").to_owned(),
        Command::ShowHidden => tr("Show or hide hidden files").to_owned(),
        Command::FolderTree => tr("Folder tree or places in sidebar").to_owned(),
        other => other.item(app).label,
    }
}

/// A plain letter, Space, Enter or an arrow would take the key from typing and moving in the list.
fn needs_modifier(chord: KeyChord) -> bool {
    let m = chord.modifiers;
    let plain_key = matches!(
        chord.key,
        Key::Char(_)
            | Key::Space
            | Key::Enter
            | Key::Backspace
            | Key::Tab
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
    );
    plain_key && !m.ctrl && !m.alt && !m.meta
}

impl FileManager {
    pub(crate) fn apply_keys(&mut self, msg: KeysMsg) -> Task<Msg> {
        let edit = &mut self.shortcut_edit;
        match msg {
            KeysMsg::Capture(command) => {
                edit.capturing = Some(command);
                edit.note = None;
            }
            KeysMsg::Cancel => edit.capturing = None,
            KeysMsg::Pressed(key, modifiers) => {
                if let Some(command) = edit.capturing {
                    self.capture_key(command, key, modifiers);
                }
            }
            KeysMsg::Reset(command) => {
                edit.capturing = None;
                self.keymap.unbind(command);
                let note = trf(
                    "{command} has its built-in keys again",
                    &[("command", &name(command, self))],
                );
                self.save_keymap(note);
            }
        }
        Task::none()
    }

    /// The key pressed while a command waits for its new shortcut.
    fn capture_key(&mut self, command: Command, key: Key, modifiers: Modifiers) {
        if key == Key::Escape && modifiers == Modifiers::NONE {
            self.shortcut_edit.capturing = None;
            return;
        }
        let key = match key {
            Key::Char(c) => Key::Char(c.to_ascii_lowercase()),
            other => other,
        };
        let chord = KeyChord::new(key, modifiers);
        if needs_modifier(chord) {
            self.shortcut_edit.note = Some(trf(
                "{key} alone is used for typing and moving; add Ctrl or Alt",
                &[("key", &chord.to_string())],
            ));
            return;
        }
        self.shortcut_edit.capturing = None;
        let typed = chord.to_string();
        let taken = Command::bindable()
            .filter(|other| *other != command && self.keymap.chord_for(*other).is_none())
            .find(|other| other.built_in_keys().and_then(|keys| keys.parse().ok()) == Some(chord));
        let replaced = self.keymap.bind(chord, command).or(taken);
        let replaced = match replaced {
            Some(other) => Some(name(other, self)),
            None if command.built_in_keys().and_then(|keys| keys.parse().ok()) == Some(chord) => None,
            None => crate::command::other_use(chord).map(|what| tr(what).to_owned()),
        };
        let note = match replaced {
            Some(other) => trf(
                "{key} now runs {command} instead of {other}",
                &[("key", &typed), ("command", &name(command, self)), ("other", &other)],
            ),
            None => trf(
                "{key} now runs {command}",
                &[("key", &typed), ("command", &name(command, self))],
            ),
        };
        self.save_keymap(note);
    }

    fn save_keymap(&mut self, note: String) {
        let saved = crate::bookmarks::config_dir().map(|dir| self.keymap.save(&dir));
        self.shortcut_edit.note = Some(match saved {
            Some(Ok(())) => note,
            Some(Err(e)) => trf(
                "{note}, but it could not be saved: {error}",
                &[("note", &note), ("error", &crate::errors::io(&e))],
            ),
            None => trf("{note} until mykrut closes (no config folder)", &[("note", &note)]),
        });
    }

    pub(crate) fn shortcuts_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let edit = &self.shortcut_edit;
        let hint = match (&edit.note, edit.capturing) {
            (Some(note), _) => note.clone(),
            (None, Some(_)) => tr("Press the new keys; Escape cancels").to_owned(),
            (None, None) => tr("Change a shortcut and press the new keys").to_owned(),
        };
        let rows = Command::bindable().enumerate().map(|(i, command)| {
            let own = self.keymap.chord_for(command);
            let keys_key = format!("set-key-{i}-keys");
            let keys = match (&own, edit.capturing == Some(command)) {
                (_, true) => label(&keys_key, tr("Press keys...")),
                (Some(own), false) => label(&keys_key, own.as_str()),
                (None, false) => muted(
                    &keys_key,
                    self.keymap.keys_of(command).unwrap_or_else(|| NO_KEYS.to_owned()),
                ),
            };
            let keys = Element::container(format!("set-key-{i}-keys-box"))
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(KEYS_WIDTH),
                        height: Dimension::Auto,
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .child(keys);
            let change = if edit.capturing == Some(command) {
                button(cx, format!("set-key-{i}-change"), tr("Cancel"))
                    .ghost()
                    .on_press(Msg::Keys(KeysMsg::Cancel))
            } else {
                button(cx, format!("set-key-{i}-change"), tr("Change"))
                    .ghost()
                    .on_press(Msg::Keys(KeysMsg::Capture(command)))
            };
            let reset = button(cx, format!("set-key-{i}-reset"), tr("Reset"))
                .ghost()
                .disabled(own.is_none())
                .on_press(Msg::Keys(KeysMsg::Reset(command)));
            row(
                cx,
                &format!("set-key-{i}"),
                Space::Sm,
                [
                    label(&format!("set-key-{i}-name"), name(command, self)).map_node(|mut n| {
                        n.layout.grow = 1.0;
                        n
                    }),
                    keys,
                    change,
                    reset,
                ],
            )
        });
        let list = Element::container(LIST_KEY)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(LIST_HEIGHT),
                },
                shrink: 0.0,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children(rows);
        let list = if edit.capturing.is_some() {
            // The dialog is a focus scope, so the window's shortcut handler does not hear the keys.
            list.on_shortcut(|key, modifiers| Some(Msg::Keys(KeysMsg::Pressed(key, modifiers))))
        } else {
            list
        };
        vec![muted("set-keys-hint", hint), list]
    }
}
