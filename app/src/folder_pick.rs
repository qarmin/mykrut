//! "Copy to...", "Move to..." and "Extract to...": a dialog that browses folders and starts a copy or move of the
//! selection, or the extraction of the selected archives, into the chosen one, like the folder choosers of Nautilus
//! and cosmic-files. It also chooses the picture of a folder, and lists the pictures too then.

use std::path::{Path, PathBuf};

use mykrut_core::copy_progress::Op;
use zelazo::app::{Key, Modifiers, Task};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    transfer::ClipboardJob,
};

pub(crate) const LIST_KEY: &str = "pick-list";

/// What the choice is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickGoal {
    Transfer(Op),
    Extract,
    /// The icon of the folders in `FolderPick::paths`.
    Picture,
}

/// What the dialog shows of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub folders: Vec<String>,
    /// Only for `PickGoal::Picture`.
    pub pictures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickMsg {
    Start(Op),
    /// "Extract to...": the selected archives go into a folder of their own inside the chosen one.
    StartExtract,
    /// Chooses the picture of these folders.
    StartPicture(Vec<PathBuf>),
    Go(PathBuf),
    Up,
    Listed {
        token: u64,
        result: Result<Listing, String>,
    },
    /// A click on an item of the list: it becomes the destination, or the picture.
    Choose(usize),
    /// A double click on an item of the list: the dialog shows what is inside a folder, a picture is taken.
    Enter(usize),
    Confirm,
    Cancel,
    Key(Key, Modifiers),
    /// Shows the name field of a new folder inside the folder shown.
    NewFolder,
    NewName(String),
    CreateFolder,
    CancelNew,
    Created(Result<PathBuf, String>),
}

/// Why the folder shown cannot take the items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    IntoItself,
    AlreadyThere,
    NoPicture,
    Unreadable,
}

impl Blocked {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::IntoItself => tr("A folder cannot go into itself."),
            Self::AlreadyThere => tr("The items are already in this folder."),
            Self::NoPicture => tr("Choose a picture."),
            Self::Unreadable => tr("This picture cannot be read."),
        }
    }
}

pub struct FolderPick {
    pub goal: PickGoal,
    pub paths: Vec<PathBuf>,
    pub dir: PathBuf,
    pub folders: Vec<String>,
    /// Listed after the folders.
    pub pictures: Vec<String>,
    /// Counts through the folders, then the pictures.
    pub chosen: Option<usize>,
    pub loading: bool,
    pub error: Option<String>,
    /// The name typed for a new folder while its field is shown.
    pub new_name: Option<String>,
    pub new_error: Option<String>,
    /// A folder just made, chosen once the listing that holds it arrives.
    choose_next: Option<String>,
    /// Bumped when keyboard moves the choice, so the list scrolls it into view once.
    pub(crate) reveal: u64,
    token: u64,
}

impl FolderPick {
    /// The chosen folder of the list, or the folder shown when none is chosen.
    pub fn destination(&self) -> PathBuf {
        self.chosen
            .and_then(|i| self.name(i))
            .map_or_else(|| self.dir.clone(), |name| self.dir.join(name))
    }

    /// How many items the list has.
    pub fn len(&self) -> usize {
        self.folders.len() + self.pictures.len()
    }

    pub fn name(&self, index: usize) -> Option<&str> {
        self.folders.iter().chain(&self.pictures).nth(index).map(String::as_str)
    }

    pub fn is_picture(&self, index: usize) -> bool {
        (self.folders.len()..self.len()).contains(&index)
    }

    /// The chosen picture.
    pub fn picture(&self) -> Option<PathBuf> {
        let name = self.name(self.chosen.filter(|&i| self.is_picture(i))?)?;
        Some(self.dir.join(name))
    }

    pub fn blocked(&self) -> Option<Blocked> {
        if self.goal == PickGoal::Picture {
            return self.picture().is_none().then_some(Blocked::NoPicture);
        }
        let dest = self.destination();
        if self.paths.iter().any(|p| dest.starts_with(p)) {
            Some(Blocked::IntoItself)
        } else if self.goal == PickGoal::Transfer(Op::Move)
            && self.paths.iter().all(|p| p.parent() == Some(dest.as_path()))
        {
            Some(Blocked::AlreadyThere)
        } else {
            None
        }
    }

    fn step(&mut self, down: bool) {
        let last = self.len().checked_sub(1);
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

fn is_picture_name(name: &str) -> bool {
    mykrut_core::mime_db::mime_by_name(name).is_some_and(|mime| mime.starts_with("image/"))
}

/// The subfolders of `dir` and, for `PickGoal::Picture`, its pictures, by name in natural order; hidden ones only when
/// `hidden` is set.
fn list(dir: &Path, hidden: bool, goal: PickGoal) -> Result<Listing, String> {
    let read = std::fs::read_dir(dir).map_err(|e| crate::errors::io(&e))?;
    let (mut folders, mut pictures) = (Vec::new(), Vec::new());
    for entry in read.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        if entry.path().is_dir() {
            folders.push(name);
        } else if goal == PickGoal::Picture && is_picture_name(&name) {
            pictures.push(name);
        }
    }
    Ok(Listing {
        folders: sorted(folders),
        pictures: sorted(pictures),
    })
}

fn sorted(names: Vec<String>) -> Vec<String> {
    let mut names: Vec<(Box<str>, String)> = names
        .into_iter()
        .map(|name| (crate::natural::fold(&name), name))
        .collect();
    names.sort_by(|(fa, a), (fb, b)| crate::natural::cmp(fa, fb, a, b));
    names.into_iter().map(|(_, name)| name).collect()
}

pub(crate) fn goal_verb(goal: PickGoal) -> &'static str {
    match goal {
        PickGoal::Transfer(Op::Copy) => tr("Copy"),
        PickGoal::Transfer(Op::Move) => tr("Move"),
        PickGoal::Extract => tr("Extract"),
        PickGoal::Picture => tr("Choose"),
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
        pick.pictures.clear();
        pick.chosen = None;
        pick.loading = true;
        pick.error = None;
        let (token, goal) = (pick.token, pick.goal);
        Task::run(move || {
            Msg::Pick(PickMsg::Listed {
                token,
                result: list(&dir, hidden, goal),
            })
        })
    }

    pub(crate) fn apply_pick(&mut self, msg: PickMsg) -> Task<Msg> {
        match msg {
            PickMsg::Start(_) | PickMsg::StartExtract | PickMsg::StartPicture(_) => {
                let (goal, paths) = match msg {
                    PickMsg::Start(op) => (PickGoal::Transfer(op), self.tab().selected_paths()),
                    PickMsg::StartPicture(folders) => (PickGoal::Picture, folders),
                    _ => (PickGoal::Extract, self.selected_archives()),
                };
                if paths.is_empty() || self.tab().in_trash() {
                    return Task::none();
                }
                self.menu = None;
                self.folder_pick = Some(FolderPick {
                    goal,
                    paths,
                    dir: PathBuf::new(),
                    folders: Vec::new(),
                    pictures: Vec::new(),
                    chosen: None,
                    loading: true,
                    error: None,
                    new_name: None,
                    new_error: None,
                    choose_next: None,
                    reveal: 0,
                    token: 0,
                });
                let dir = match self.folder_pick.as_ref().map(|p| (p.goal, p.paths.as_slice())) {
                    // the cover of an album is usually inside
                    Some((PickGoal::Picture, [folder])) => folder.clone(),
                    Some((PickGoal::Picture, _)) => self.tab().current.clone(),
                    _ => self.pick_start_dir(),
                };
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
            PickMsg::Enter(index) if self.folder_pick.as_ref().is_some_and(|p| p.is_picture(index)) => {
                if let Some(pick) = &mut self.folder_pick {
                    pick.chosen = Some(index);
                }
                return self.apply_pick(PickMsg::Confirm);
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
                        Ok(listing) => {
                            pick.folders = listing.folders;
                            pick.pictures = listing.pictures;
                        }
                        Err(error) => pick.error = Some(error),
                    }
                    if let Some(made) = pick.choose_next.take() {
                        pick.chosen = pick.folders.iter().position(|f| *f == made);
                        pick.reveal += 1;
                    }
                    if pick.len() > 0 {
                        // On the list, not the first button, so Enter is not taken by "Up".
                        return Task::focus(LIST_KEY);
                    }
                }
            }
            PickMsg::Choose(index) => {
                if let Some(pick) = &mut self.folder_pick {
                    pick.chosen = (pick.chosen != Some(index)).then_some(index);
                }
                self.sample_picked_picture();
            }
            PickMsg::Confirm => {
                let blocked = self.folder_pick.as_ref().is_none_or(|p| self.pick_blocked(p).is_some());
                let Some(pick) = self.folder_pick.take_if(|_| !blocked) else {
                    return Task::none();
                };
                let dest = pick.destination();
                if pick.goal == PickGoal::Picture {
                    self.picture_folders(&pick.paths, Some(&dest));
                    return Task::none();
                }
                self.pick_last_dir = Some(dest.clone());
                match pick.goal {
                    PickGoal::Transfer(op) => self.begin_transfer_to(ClipboardJob { paths: pick.paths, op }, dest),
                    PickGoal::Extract => return self.extract_task(pick.paths, None, Some(dest)),
                    PickGoal::Picture => {}
                }
            }
            PickMsg::Cancel => {
                self.folder_pick = None;
                self.picture_chooser_closed();
            }
            PickMsg::Key(key, modifiers) => return self.pick_key(key, modifiers),
            PickMsg::NewFolder
            | PickMsg::NewName(_)
            | PickMsg::CreateFolder
            | PickMsg::CancelNew
            | PickMsg::Created(_) => return self.pick_new_folder(msg),
        }
        Task::none()
    }

    /// Keys while the dialog is open: arrows choose, Enter goes into the chosen folder (Ctrl+Enter copies or moves
    /// there), Backspace and Alt+Up go to the parent.
    fn pick_new_folder(&mut self, msg: PickMsg) -> Task<Msg> {
        let Some(pick) = &mut self.folder_pick else {
            return Task::none();
        };
        match msg {
            PickMsg::NewFolder => {
                pick.new_name = Some(String::new());
                pick.new_error = None;
                return Task::focus(crate::folder_pick_view::NEW_NAME_KEY);
            }
            PickMsg::NewName(text) => {
                pick.new_name = Some(text);
                pick.new_error = None;
            }
            PickMsg::CancelNew => {
                pick.new_name = None;
                pick.new_error = None;
            }
            PickMsg::CreateFolder => {
                let Some(name) = pick.new_name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
                    return Task::none();
                };
                if let Some(why) = invalid_name(name) {
                    pick.new_error = Some(why.to_owned());
                    return Task::none();
                }
                let path = pick.dir.join(name);
                return Task::run(move || Msg::Pick(PickMsg::Created(make_folder(path))));
            }
            PickMsg::Created(Ok(path)) => {
                pick.new_name = None;
                pick.choose_next = path.file_name().map(|n| n.to_string_lossy().into_owned());
                let dir = pick.dir.clone();
                return self.pick_go_keeping_choice(dir);
            }
            PickMsg::Created(Err(error)) => pick.new_error = Some(error),
            _ => {}
        }
        Task::none()
    }

    fn pick_go_keeping_choice(&mut self, dir: PathBuf) -> Task<Msg> {
        let next = self.folder_pick.as_mut().and_then(|p| p.choose_next.take());
        let task = self.pick_go(dir);
        if let Some(pick) = &mut self.folder_pick {
            pick.choose_next = next;
        }
        task
    }

    pub(crate) fn pick_key(&mut self, key: Key, modifiers: Modifiers) -> Task<Msg> {
        let Some(pick) = &mut self.folder_pick else {
            return Task::none();
        };
        if pick.new_name.is_some() {
            return match key {
                Key::Escape => self.apply_pick(PickMsg::CancelNew),
                _ => Task::none(),
            };
        }
        let msg = match key {
            Key::Escape => PickMsg::Cancel,
            Key::Down | Key::Up if modifiers.alt => PickMsg::Up,
            Key::Down | Key::Up => {
                pick.step(key == Key::Down);
                self.sample_picked_picture();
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
}

fn invalid_name(name: &str) -> Option<&'static str> {
    if name == "." || name == ".." {
        Some(tr("This name is reserved."))
    } else if name.contains('/') {
        Some(tr("A folder name cannot contain \"/\"."))
    } else {
        None
    }
}

fn make_folder(path: PathBuf) -> Result<PathBuf, String> {
    match std::fs::create_dir(&path) {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(tr("A folder or file with this name already exists.").to_owned())
        }
        Err(e) => Err(crate::errors::io(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Blocked, FolderPick, Op, PickGoal};

    fn pick(op: Op, dir: &str, folders: &[&str], chosen: Option<usize>) -> FolderPick {
        FolderPick {
            goal: PickGoal::Transfer(op),
            paths: vec!["/a/docs".into(), "/a/notes.txt".into()],
            dir: dir.into(),
            folders: folders.iter().map(|f| (*f).to_owned()).collect(),
            pictures: Vec::new(),
            chosen,
            loading: false,
            error: None,
            new_name: None,
            new_error: None,
            choose_next: None,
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
