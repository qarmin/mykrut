//! Shortcuts of the user's own, read from `shortcuts.toml` beside the settings: each binds a key chord to a menu bar
//! [`Command`], before the built-in keys of `nav.rs`, and the menu bar shows them.
//!
//! ```toml
//! [shortcuts]
//! "Ctrl+Alt+N" = "new-window"
//! "F4" = "split-view"
//! ```

use std::{collections::HashMap, path::Path};

use serde::Deserialize;
use tracing::warn;
use zelazo::app::KeyChord;

use crate::menu_bar_ui::Command;

pub const SHORTCUTS_FILE: &str = "shortcuts.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    shortcuts: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    bindings: HashMap<KeyChord, Command>,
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
        assert_eq!(Keymap::parse("not toml ["), Keymap::default());
        assert_eq!(
            Keymap::parse("[other]\n"),
            Keymap::default(),
            "unknown tables are rejected"
        );
    }
}
