//! "Copy to..." and "Move to...": a dialog that browses folders and starts a copy or move of the selection into the
//! chosen one, like the folder choosers of Nautilus and cosmic-files.

use std::path::{Path, PathBuf};

use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Key, Modifiers, Space, Task, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Role, Size, State, Style, TextAlign, Token, tokens::color,
    },
    widgets::{button, dialog_with_width, muted, row, virtual_list},
};

use crate::{
    icons,
    model::{FileManager, Msg},
    places::Place,
    transfer::ClipboardJob,
};

const DIALOG_WIDTH: f32 = 600.0;
const PLACES_WIDTH: f32 = 150.0;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 280.0;
const ICON_SIZE: u32 = 18;
pub(crate) const LIST_KEY: &str = "pick-list";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickMsg {
    Start(Op),
    Go(PathBuf),
    Up,
    Listed {
        token: u64,
        result: Result<Vec<String>, String>,
    },
    /// A click on a folder of the list: it becomes the destination.
    Choose(usize),
    /// A double click on a folder of the list: the dialog shows what is inside.
    Enter(usize),
    Confirm,
    Cancel,
    Key(Key, Modifiers),
}

/// Why the folder shown cannot take the items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    IntoItself,
    AlreadyThere,
}

impl Blocked {
    fn text(self) -> &'static str {
        match self {
            Self::IntoItself => "A folder cannot go into itself.",
            Self::AlreadyThere => "The items are already in this folder.",
        }
    }
}

pub struct FolderPick {
    pub op: Op,
    pub paths: Vec<PathBuf>,
    pub dir: PathBuf,
    pub folders: Vec<String>,
    pub chosen: Option<usize>,
    pub loading: bool,
    pub error: Option<String>,
    /// Bumped when keyboard moves the choice, so the list scrolls it into view once.
    reveal: u64,
    token: u64,
}

impl FolderPick {
    /// The chosen folder of the list, or the folder shown when none is chosen.
    pub fn destination(&self) -> PathBuf {
        self.chosen
            .and_then(|i| self.folders.get(i))
            .map_or_else(|| self.dir.clone(), |name| self.dir.join(name))
    }

    pub fn blocked(&self) -> Option<Blocked> {
        let dest = self.destination();
        if self.paths.iter().any(|p| dest.starts_with(p)) {
            Some(Blocked::IntoItself)
        } else if self.op == Op::Move && self.paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            Some(Blocked::AlreadyThere)
        } else {
            None
        }
    }

    fn step(&mut self, down: bool) {
        let last = self.folders.len().checked_sub(1);
        self.chosen = match (self.chosen, last) {
            (_, None) => None,
            (None, Some(_)) if down => Some(0),
            (None, last) => last,
            (Some(i), Some(last)) if down => Some((i + 1).min(last)),
            (Some(i), _) => Some(i.saturating_sub(1)),
        };
        self.reveal += 1;
    }
}

/// The subfolders of `dir` by name in natural order; hidden ones only when `hidden` is set.
fn list_folders(dir: &Path, hidden: bool) -> Result<Vec<String>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut names: Vec<(Box<str>, String)> = read
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| hidden || !name.starts_with('.'))
        .map(|name| (crate::natural::fold(&name), name))
        .collect();
    names.sort_by(|(fa, a), (fb, b)| crate::natural::cmp(fa, fb, a, b));
    Ok(names.into_iter().map(|(_, name)| name).collect())
}

fn op_verb(op: Op) -> &'static str {
    match op {
        Op::Copy => "Copy",
        Op::Move => "Move",
    }
}

impl FileManager {
    fn pick_start_dir(&self) -> PathBuf {
        let other = self.other_pane().map(|i| self.tab_at(i).current.clone());
        other
            .or_else(|| self.pick_last_dir.clone().filter(|d| d.is_dir()))
            .unwrap_or_else(|| self.tab().current.clone())
    }

    fn pick_go(&mut self, dir: PathBuf) -> Task<Msg> {
        let hidden = self.show_hidden;
        let Some(pick) = &mut self.folder_pick else {
            return Task::none();
        };
        if crate::mock::outside_sandbox(&dir) {
            return Task::none();
        }
        pick.token += 1;
        pick.dir.clone_from(&dir);
        pick.folders.clear();
        pick.chosen = None;
        pick.loading = true;
        pick.error = None;
        let token = pick.token;
        Task::run(move || {
            Msg::Pick(PickMsg::Listed {
                token,
                result: list_folders(&dir, hidden),
            })
        })
    }

    pub(crate) fn apply_pick(&mut self, msg: PickMsg) -> Task<Msg> {
        match msg {
            PickMsg::Start(op) => {
                let paths = self.tab().selected_paths();
                if paths.is_empty() || self.tab().in_trash() {
                    return Task::none();
                }
                self.menu = None;
                self.folder_pick = Some(FolderPick {
                    op,
                    paths,
                    dir: PathBuf::new(),
                    folders: Vec::new(),
                    chosen: None,
                    loading: true,
                    error: None,
                    reveal: 0,
                    token: 0,
                });
                let dir = self.pick_start_dir();
                return self.pick_go(dir);
            }
            PickMsg::Go(dir) => return self.pick_go(dir),
            PickMsg::Up => {
                let parent = self
                    .folder_pick
                    .as_ref()
                    .and_then(|p| p.dir.parent().map(Path::to_path_buf));
                if let Some(parent) = parent {
                    return self.pick_go(parent);
                }
            }
            PickMsg::Enter(index) => {
                let dir = self
                    .folder_pick
                    .as_ref()
                    .and_then(|p| p.folders.get(index).map(|name| p.dir.join(name)));
                if let Some(dir) = dir {
                    return self.pick_go(dir);
                }
            }
            PickMsg::Listed { token, result } => {
                if let Some(pick) = self.folder_pick.as_mut().filter(|p| p.token == token) {
                    pick.loading = false;
                    match result {
                        Ok(folders) => pick.folders = folders,
                        Err(error) => pick.error = Some(error),
                    }
                    if !pick.folders.is_empty() {
                        // On the list, not the first button, so Enter is not taken by "Up".
                        return Task::focus(LIST_KEY);
                    }
                }
            }
            PickMsg::Choose(index) => {
                if let Some(pick) = &mut self.folder_pick {
                    pick.chosen = (pick.chosen != Some(index)).then_some(index);
                }
            }
            PickMsg::Confirm => {
                let Some(pick) = self.folder_pick.take_if(|p| p.blocked().is_none()) else {
                    return Task::none();
                };
                let dest = pick.destination();
                self.pick_last_dir = Some(dest.clone());
                self.begin_transfer_to(
                    ClipboardJob {
                        paths: pick.paths,
                        op: pick.op,
                    },
                    dest,
                );
            }
            PickMsg::Cancel => self.folder_pick = None,
            PickMsg::Key(key, modifiers) => return self.pick_key(key, modifiers),
        }
        Task::none()
    }

    /// Keys while the dialog is open: arrows choose, Enter goes into the chosen folder (Ctrl+Enter copies or moves
    /// there), Backspace and Alt+Up go to the parent.
    pub(crate) fn pick_key(&mut self, key: Key, modifiers: Modifiers) -> Task<Msg> {
        let Some(pick) = &mut self.folder_pick else {
            return Task::none();
        };
        let msg = match key {
            Key::Escape => PickMsg::Cancel,
            Key::Down | Key::Up if modifiers.alt => PickMsg::Up,
            Key::Down | Key::Up => {
                pick.step(key == Key::Down);
                return Task::none();
            }
            Key::Backspace => PickMsg::Up,
            Key::Enter => match pick.chosen {
                Some(index) if !modifiers.ctrl => PickMsg::Enter(index),
                _ => PickMsg::Confirm,
            },
            _ => return Task::none(),
        };
        self.apply_pick(msg)
    }

    pub(crate) fn folder_pick_dialog(&self, cx: &ViewCx, pick: &FolderPick) -> Element<Msg> {
        let count = pick.paths.len();
        let title = format!(
            "{} {count} {} to",
            op_verb(pick.op),
            if count == 1 { "item" } else { "items" }
        );
        let has_parent = pick.dir.parent().is_some_and(|p| !crate::mock::outside_sandbox(p));
        let up = button(cx, "pick-up", "Up")
            .secondary()
            .disabled(!has_parent)
            .on_press(Msg::Pick(PickMsg::Up));
        let location = muted("pick-location", pick.dir.display().to_string());
        let header = row(cx, "pick-header", Space::Sm, [up, location]);
        let browser = Element::container("pick-browser")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                gap: cx.space(Space::Sm),
                ..LayoutStyle::default()
            })
            .child(self.pick_places(cx, &pick.dir))
            .child(Self::pick_list(cx, pick));
        let blocked = pick.blocked();
        let note = match (&pick.error, blocked) {
            (Some(error), _) => error.clone(),
            (None, Some(why)) => why.text().to_owned(),
            (None, None) => format!("Into {}", pick.destination().display()),
        };
        let confirm = button(cx, "pick-ok", op_verb(pick.op))
            .primary()
            .disabled(blocked.is_some() || pick.error.is_some())
            .on_press(Msg::Pick(PickMsg::Confirm));
        let buttons = row(
            cx,
            "pick-buttons",
            Space::Sm,
            [
                button(cx, "pick-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::Pick(PickMsg::Cancel)),
                confirm,
            ],
        );
        dialog_with_width(
            cx,
            "pick",
            &title,
            DIALOG_WIDTH,
            [header, browser, muted("pick-note", note), buttons],
        )
        .on_key(|key, modifiers| {
            matches!(key, Key::Escape | Key::Up | Key::Down | Key::Backspace)
                .then_some(Msg::Pick(PickMsg::Key(key, modifiers)))
        })
    }

    fn pick_places(&self, cx: &ViewCx, dir: &Path) -> Element<Msg> {
        let trash = mykrut_core::trash_io::trash_files_dir();
        let places = self.places.iter().filter(|p: &&Place| Some(&p.path) != trash.as_ref());
        let buttons = places.enumerate().map(|(i, place)| {
            let key = format!("pick-place-{i}");
            let pick = button(cx, key.as_str(), place.name.clone()).align(TextAlign::Start);
            let pick = if place.path == dir {
                pick.secondary()
            } else {
                pick.ghost()
            };
            pick.with_icon(icons::themed(format!("{key}-icon"), place.icon, ICON_SIZE))
                .on_press(Msg::Pick(PickMsg::Go(place.path.clone())))
        });
        Element::container("pick-places")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Xs),
                size: Size {
                    width: Dimension::Px(PLACES_WIDTH),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(buttons)
    }

    fn pick_list(cx: &ViewCx, pick: &FolderPick) -> Element<Msg> {
        let reveal_y = pick
            .chosen
            .map_or(0.0, |i| f64::from(ROW_HEIGHT) * i as f64 - f64::from(LIST_HEIGHT) / 2.0);
        let list = virtual_list(cx, LIST_KEY, "Folders", pick.folders.len(), ROW_HEIGHT)
            .height(LIST_HEIGHT)
            .scroll_to(pick.reveal, reveal_y)
            .build(|i| {
                let Some(name) = pick.folders.get(i) else {
                    return Element::container(format!("pick-empty-{i}"));
                };
                let selected = pick.chosen == Some(i);
                let fill = if selected { color::SELECTION } else { color::SURFACE };
                Element::new(format!("pick-row-{i}"), Role::ListItem)
                    .named(name.clone())
                    .state(State {
                        selected,
                        ..State::default()
                    })
                    .layout(LayoutStyle {
                        align_items: Align::Center,
                        gap: 6.0,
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
                    .child(icons::themed(format!("pick-row-icon-{i}"), "folder", ICON_SIZE))
                    .child(Element::text(format!("pick-label-{i}"), name.clone()))
                    .on_pointer_down(move |p| {
                        Msg::Pick(if p.clicks >= 2 {
                            PickMsg::Enter(i)
                        } else {
                            PickMsg::Choose(i)
                        })
                    })
            })
            // Enter does not bubble, so the list hears it itself while it has the focus.
            .on_key(|key, modifiers| (key == Key::Enter).then_some(Msg::Pick(PickMsg::Key(key, modifiers))));
        let placeholder = if pick.loading {
            Some("Loading...")
        } else if pick.folders.is_empty() && pick.error.is_none() {
            Some("No folders here.")
        } else {
            None
        };
        let mut pane = Element::container("pick-pane").layout(LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            basis: Dimension::Px(0.0),
            ..LayoutStyle::default()
        });
        pane = match placeholder {
            Some(text) => pane.child(muted("pick-placeholder", text)),
            None => pane.child(list),
        };
        pane
    }
}

#[cfg(test)]
mod tests {
    use super::{Blocked, FolderPick, Op};

    fn pick(op: Op, dir: &str, folders: &[&str], chosen: Option<usize>) -> FolderPick {
        FolderPick {
            op,
            paths: vec!["/a/docs".into(), "/a/notes.txt".into()],
            dir: dir.into(),
            folders: folders.iter().map(|f| (*f).to_owned()).collect(),
            chosen,
            loading: false,
            error: None,
            reveal: 0,
            token: 0,
        }
    }

    #[test]
    fn a_folder_cannot_go_into_itself_and_a_move_needs_another_folder() {
        assert_eq!(
            pick(Op::Copy, "/a/docs/sub", &[], None).blocked(),
            Some(Blocked::IntoItself)
        );
        assert_eq!(
            pick(Op::Copy, "/a", &["docs"], Some(0)).blocked(),
            Some(Blocked::IntoItself)
        );
        assert_eq!(
            pick(Op::Move, "/a", &["docs", "x"], None).blocked(),
            Some(Blocked::AlreadyThere)
        );
        assert_eq!(pick(Op::Copy, "/a", &[], None).blocked(), None);
        assert_eq!(pick(Op::Move, "/a", &["docs", "x"], Some(1)).blocked(), None);
        assert_eq!(
            pick(Op::Move, "/a", &["docs", "x"], Some(1)).destination(),
            std::path::Path::new("/a/x")
        );
    }

    #[test]
    fn arrows_walk_the_list_and_stop_at_its_ends() {
        let mut p = pick(Op::Copy, "/b", &["one", "two"], None);
        p.step(true);
        assert_eq!(p.chosen, Some(0));
        p.step(true);
        p.step(true);
        assert_eq!(p.chosen, Some(1));
        p.step(false);
        p.step(false);
        assert_eq!(p.chosen, Some(0));
        let mut empty = pick(Op::Copy, "/b", &[], None);
        empty.step(false);
        assert_eq!(empty.chosen, None);
    }
}
