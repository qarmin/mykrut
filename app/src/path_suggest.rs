//! Folder suggestions under the location field while a path is typed (Nautilus, Nemo): the subfolders whose names
//! start with the last typed component, read off the UI thread; Up / Down choose one, Enter or a click opens it.

use std::path::PathBuf;

use zelazo::{
    app::{Element, Key, Task, ViewCx},
    ir::{Align, Anchor, AnchorSide, Dimension, Edges, Layer, LayoutStyle, Role, Size, State, Style, Token, tokens},
    widgets::card,
};

use crate::model::{FileManager, Msg};

const MAX_SHOWN: usize = 8;
const ROW_HEIGHT: f32 = 26.0;
const POPUP_WIDTH: f32 = 360.0;
const POPUP_GAP: f32 = 2.0;
const ICON_SIZE: u32 = 16;
const ICON_GAP: f32 = 8.0;
const SEPARATOR: char = '/';
/// The suggestions of the window toolbar's location field; a split pane's field `t{n}-path` has `t{n}-path-suggest`.
#[cfg(test)]
pub const POPUP_KEY: &str = "path-suggest";

/// The suggestions for the location text they were read for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    pub text: String,
    /// Folder names below the typed parent, in name order.
    pub names: Vec<String>,
    /// The folder the parent of the typed component expands to (`~` resolved), ending in a separator.
    pub dir: String,
    pub pick: Option<usize>,
}

impl Suggestions {
    /// The full location of suggestion `index`.
    pub fn path(&self, index: usize) -> Option<PathBuf> {
        self.names
            .get(index)
            .map(|name| PathBuf::from(format!("{}{name}", self.dir)))
    }

    fn step(&mut self, down: bool) {
        let last = self.names.len().checked_sub(1);
        self.pick = match (self.pick, down) {
            (None, true) => last.map(|_| 0),
            (None, false) => last,
            (Some(at), true) => Some((at + 1).min(last.unwrap_or(0))),
            (Some(at), false) => at.checked_sub(1),
        };
    }
}

/// Reads the suggestions for `text` (blocking: lists one folder).
fn read(text: &str, show_hidden: bool) -> Suggestions {
    let home = dirs::home_dir();
    let Some(done) = mykrut_core::completion::complete_path(text, home.as_deref(), show_hidden) else {
        return Suggestions {
            text: text.to_owned(),
            ..Suggestions::default()
        };
    };
    let dir = done
        .text
        .rfind(SEPARATOR)
        .and_then(|i| done.text.get(..=i))
        .map_or_else(String::new, str::to_owned);
    let dir = if done.candidates.len() == 1 {
        // a single match is completed with its separator: the parent is one level up
        let trimmed = dir.trim_end_matches(SEPARATOR);
        trimmed
            .rfind(SEPARATOR)
            .and_then(|i| trimmed.get(..=i))
            .unwrap_or(&dir)
            .to_owned()
    } else {
        dir
    };
    let mut names = done.candidates;
    names.truncate(MAX_SHOWN);
    Suggestions {
        text: text.to_owned(),
        names,
        dir,
        pick: None,
    }
}

/// `~` and `~/...` typed in the location field stand for the home folder, as in a shell.
pub fn expand_home(typed: &str, home: Option<&std::path::Path>) -> String {
    let trimmed = typed.trim();
    match (trimmed.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(SEPARATOR) => {
            format!("{}{rest}", home.display())
        }
        _ => typed.to_owned(),
    }
}

impl FileManager {
    /// The location text changed: suggestions for it are read in the background.
    pub(crate) fn path_edited(&mut self, text: String) -> Task<Msg> {
        self.tab_mut().path_text = text;
        self.suggest_path()
    }

    /// Reads the suggestions for the current location text.
    pub(crate) fn suggest_path(&mut self) -> Task<Msg> {
        let hidden = self.show_hidden;
        let tab = self.tab_mut();
        let text = tab.path_text.clone();
        if crate::remote_uri::is_remote_uri(&text) || !text.contains(SEPARATOR) && !text.starts_with('~') {
            tab.suggest = Suggestions::default();
            return Task::none();
        }
        let id = tab.id;
        let place = expand_home(&text, dirs::home_dir().as_deref());
        crate::apart::run(place.into(), move |_| Msg::PathSuggested(id, read(&text, hidden)))
    }

    pub(crate) fn path_suggested(&mut self, id: u64, found: Suggestions) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
            && tab.editing_path
            && tab.path_text == found.text
        {
            tab.suggest = found;
        }
    }

    pub(crate) fn path_suggest_step(&mut self, down: bool) {
        self.tab_mut().suggest.step(down);
    }

    /// The folder Enter opens: the chosen suggestion, else the typed text.
    pub(crate) fn path_to_open(&self, typed: &str) -> String {
        let suggest = &self.tab().suggest;
        suggest
            .pick
            .filter(|_| suggest.text == self.tab().path_text)
            .and_then(|i| suggest.path(i))
            .map_or_else(
                || expand_home(typed, dirs::home_dir().as_deref()),
                |p| p.display().to_string(),
            )
    }

    /// The location field, with the suggestions under it while there are any.
    pub(crate) fn path_field(&self, cx: &ViewCx, key: &str, field: Element<Msg>) -> Element<Msg> {
        let field = field.on_key(|key, _| match key {
            Key::Down => Some(Msg::PathSuggestStep(true)),
            Key::Up => Some(Msg::PathSuggestStep(false)),
            _ => None,
        });
        let suggest = &self.tab().suggest;
        let popup_key = format!("{key}-suggest");
        if suggest.names.is_empty() || suggest.text != self.tab().path_text {
            return field;
        }
        let rows: Vec<Element<Msg>> = suggest
            .names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let folder = suggest.path(i).unwrap_or_default();
                let icon = self.folder_icon(format!("{popup_key}-{i}-icon"), &folder, ICON_SIZE);
                suggestion_row(&popup_key, i, name, icon, suggest.pick == Some(i))
            })
            .collect();
        let popup = card(cx, &popup_key, rows)
            .layer(Layer::Popup)
            .anchored(Anchor::new(AnchorSide::Bottom).gap(POPUP_GAP).fit())
            .map_node(|mut n| {
                n.layout.size.width = Dimension::Px(POPUP_WIDTH);
                n.layout.padding = Edges::all(4.0);
                n.layout.gap = 0.0;
                n.style.effects.elevation = Some(Token::new(tokens::elevation::HIGH));
                n
            });
        Element::container(format!("{key}-box"))
            .layout(LayoutStyle {
                grow: 1.0,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .with_children([crate::view::fill(field), popup])
    }
}

fn suggestion_row(popup_key: &str, index: usize, name: &str, icon: Element<Msg>, picked: bool) -> Element<Msg> {
    let fill = if picked {
        tokens::color::SELECTION
    } else {
        tokens::color::SURFACE
    };
    let shown = format!("{name}{SEPARATOR}");
    Element::new(format!("{popup_key}-{index}"), Role::ListItem)
        .named(shown.clone())
        .state(State {
            selected: picked,
            ..State::default()
        })
        .layout(LayoutStyle {
            align_items: Align::Center,
            gap: ICON_GAP,
            padding: Edges::symmetric(0.0, 8.0),
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(ROW_HEIGHT),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(fill)),
            ..Style::default()
        })
        .child(icon)
        .child(Element::text(format!("{popup_key}-{index}-label"), shown))
        .on_pointer_down(move |_| Msg::PathSuggestOpen(index))
}

#[cfg(test)]
mod tests {
    use super::{Suggestions, expand_home, read};

    #[test]
    fn a_leading_tilde_is_the_home_folder() {
        let home = std::path::Path::new("/home/u");
        assert_eq!(expand_home("~", Some(home)), "/home/u");
        assert_eq!(expand_home("~/Music ", Some(home)), "/home/u/Music");
        assert_eq!(expand_home("~other", Some(home)), "~other");
        assert_eq!(expand_home("/tmp/~", Some(home)), "/tmp/~");
    }

    #[test]
    fn suggestions_are_the_matching_subfolders_with_their_parent() {
        let dir = crate::tests::test_root().join(format!("mykrut-suggest-{}", std::process::id()));
        for name in ["photos", "projects", "music"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("plain.txt"), b"").unwrap();
        let parent = format!("{}/", dir.display());
        let found = read(&format!("{parent}p"), false);
        assert_eq!(found.names, ["photos", "projects"]);
        assert_eq!(found.dir, parent);
        assert_eq!(found.path(1), Some(dir.join("projects")));
        let one = read(&format!("{parent}mu"), false);
        assert_eq!(one.names, ["music"]);
        assert_eq!(one.path(0), Some(dir.join("music")), "a single match keeps its parent");
        assert_eq!(read(&parent, false).names.len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_arrows_move_the_choice_within_the_suggestions() {
        let mut s = Suggestions {
            names: vec!["a".into(), "b".into()],
            ..Suggestions::default()
        };
        s.step(true);
        assert_eq!(s.pick, Some(0));
        s.step(true);
        s.step(true);
        assert_eq!(s.pick, Some(1));
        s.step(false);
        s.step(false);
        assert_eq!(s.pick, None, "up from the first goes back to the typed text");
    }
}
