//! Shortcuts of the user's own, read from `shortcuts.toml` beside the settings: each binds a key chord to a menu bar
//! [`Command`], before the built-in keys of `nav.rs`, and the menu bar shows them.
//!
//! ```toml
//! [shortcuts]
//! "Ctrl+Alt+N" = "new-window"
//! "F4" = "split-view"
//! ```

use std::{collections::HashMap, path::Path};

use serde::{Deserialize, Serialize};
use tracing::warn;
use zelazo::app::KeyChord;

use crate::command::Command;

pub const SHORTCUTS_FILE: &str = "shortcuts.toml";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    shortcuts: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    bindings: HashMap<KeyChord, Command>,
}

pub fn file() -> Option<std::path::PathBuf> {
    crate::bookmarks::config_dir().map(|dir| dir.join(SHORTCUTS_FILE))
}

impl Keymap {
    /// Bindings of a `shortcuts.toml` text; a chord or command that is not understood is skipped with a warning.
    pub fn parse(text: &str) -> Self {
        let file: File = match toml::from_str(text) {
            Ok(file) => file,
            Err(err) => {
                warn!(%err, "malformed {SHORTCUTS_FILE}, using the built-in shortcuts only");
                return Self::default();
            }
        };
        let mut bindings = HashMap::new();
        for (chord, command) in file.shortcuts {
            match (chord.parse::<KeyChord>(), Command::from_id(&command)) {
                (Ok(chord), Some(command)) => {
                    bindings.insert(chord, command);
                }
                (Err(err), _) => warn!(%err, "{SHORTCUTS_FILE}: skipped"),
                (_, None) => warn!(command, "{SHORTCUTS_FILE}: unknown command, skipped"),
            }
        }
        Self { bindings }
    }

    pub fn load(config_dir: Option<&Path>) -> Self {
        config_dir
            .and_then(|dir| std::fs::read_to_string(dir.join(SHORTCUTS_FILE)).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    pub fn command(&self, chord: KeyChord) -> Option<Command> {
        self.bindings.get(&chord).copied()
    }

    /// Binds `chord` to `command` in place of the command's other chords; returns the command the chord ran before.
    pub fn bind(&mut self, chord: KeyChord, command: Command) -> Option<Command> {
        self.bindings.retain(|_, c| *c != command);
        self.bindings.insert(chord, command).filter(|old| *old != command)
    }

    /// Drops the user's chords of `command`, so its built-in keys apply again.
    pub fn unbind(&mut self, command: Command) {
        self.bindings.retain(|_, c| *c != command);
    }

    /// The `shortcuts.toml` text of the bindings, sorted by chord.
    pub fn to_text(&self) -> String {
        let shortcuts = self
            .bindings
            .iter()
            .filter_map(|(chord, command)| Some((chord.to_string(), command.id()?.to_owned())))
            .collect();
        toml::to_string(&File { shortcuts }).unwrap_or_default()
    }

    pub fn save(&self, config_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir)?;
        crate::fs_atomic::write_atomic(&config_dir.join(SHORTCUTS_FILE), self.to_text().as_bytes())
    }

    /// The keys that run `command` now: the user's, else the built-in ones unless the user gave them to another.
    pub fn keys_of(&self, command: Command) -> Option<String> {
        self.chord_for(command).or_else(|| {
            let built_in = command.built_in_keys()?;
            self.still_does(built_in, Some(command)).then(|| built_in.to_owned())
        })
    }

    /// Whether the built-in `keys` of `command` (or of something that is none) were not given to another one.
    fn still_does(&self, keys: &str, command: Option<Command>) -> bool {
        let taken = keys.parse().ok().and_then(|chord| self.command(chord));
        taken.is_none() || taken == command
    }

    /// `keys` as an entry of a context menu shows them, after the user's changes.
    pub fn shown(&self, keys: String, command: Option<Command>) -> Option<String> {
        match command {
            Some(command) if keys.parse::<KeyChord>().is_ok() => self.keys_of(command),
            _ => self.still_does(&keys, command).then_some(keys),
        }
    }

    /// The user's chord for `command`, the first in written order when there are several.
    pub fn chord_for(&self, command: Command) -> Option<String> {
        let mut chords: Vec<String> = self
            .bindings
            .iter()
            .filter(|(_, c)| **c == command)
            .map(|(chord, _)| chord.to_string())
            .collect();
        chords.sort_unstable();
        chords.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use zelazo::app::{Key, Modifiers};

    use super::*;

    #[test]
    fn chords_bind_commands_and_mistakes_are_skipped() {
        let map = Keymap::parse(
            "[shortcuts]\n\"Ctrl+Alt+N\" = \"new-window\"\n\"F4\" = \"split-view\"\n\"Hyper+X\" = \"copy\"\n\"F9\" = \"no-such\"\n",
        );
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            map.command(KeyChord::new(Key::Char('n'), ctrl_alt)),
            Some(Command::NewWindow)
        );
        assert_eq!(
            map.command(KeyChord::new(Key::F(4), Modifiers::NONE)),
            Some(Command::ToggleSplit)
        );
        assert_eq!(map.bindings.len(), 2);
        assert_eq!(map.chord_for(Command::NewWindow).as_deref(), Some("Ctrl+Alt+N"));
        assert_eq!(
            Keymap::parse(&map.to_text()),
            map,
            "the text reads back as the same map"
        );
        let mut edited = map;
        let f4 = KeyChord::new(Key::F(4), Modifiers::NONE);
        assert_eq!(edited.bind(f4, Command::NewWindow), Some(Command::ToggleSplit));
        assert_eq!(
            edited.chord_for(Command::NewWindow).as_deref(),
            Some("F4"),
            "the old chord went"
        );
        assert_eq!(edited.chord_for(Command::ToggleSplit), None);
        edited.unbind(Command::NewWindow);
        assert_eq!(edited, Keymap::default());
        assert_eq!(Keymap::parse("not toml ["), Keymap::default());
        assert_eq!(
            Keymap::parse("[other]\n"),
            Keymap::default(),
            "unknown tables are rejected"
        );
    }
}
