use std::path::{Component, Path, PathBuf};

use mykrut_core::completion::PathCompletion;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{
        Align, Dimension, LayoutStyle, Overflow, Size, Style, Token,
        tokens::{color, radius, typography},
    },
    widgets::{button, row},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    path_suggest::expand_home,
    place_names::NamedRoot,
    search::Collection,
};

/// Key of the location field.
pub const PATH_FIELD: &str = "path";
/// How many candidate folders the status line names when Tab cannot decide.
const SHOWN_CANDIDATES: usize = 8;
/// Height of the line above each pane in split view.
const PANE_MARK_PX: f32 = 2.0;

/// Longer paths show `...` (a jump to the first hidden folder) and the last folders, so the end stays visible. This
/// count holds until the strip has been laid out once and its real width is known.
const MAX_CRUMBS: usize = 8;
/// Estimated width of a crumb: its characters plus the button padding and the arrow before it.
const CRUMB_CHAR_PX: f32 = 7.5;
const CRUMB_PAD_PX: f32 = 36.0;
const CRUMB_ARROW_PX: u32 = 12;
const COLLECTION_ICON_PX: u32 = 16;
const MORE_CRUMB_PX: f32 = 50.0;

/// How many of the last `labels` fit in `width`, leaving room for `...` when some are hidden; at least one.
fn crumbs_that_fit(labels: &[usize], width: f32) -> usize {
    let cost = |chars: usize| chars as f32 * CRUMB_CHAR_PX + CRUMB_PAD_PX;
    let mut used = 0.0;
    let mut fit = 0;
    for (taken, chars) in labels.iter().rev().enumerate() {
        let hidden_after = labels.len() - taken - 1;
        let reserve = if hidden_after > 0 { MORE_CRUMB_PX } else { 0.0 };
        if used + cost(*chars) + reserve > width {
            break;
        }
        used += cost(*chars);
        fit = taken + 1;
    }
    fit.max(1)
}

fn crumb_arrow(key: String) -> Element<Msg> {
    crate::icons::mono(key, "forward", CRUMB_ARROW_PX).map_node(|mut n| {
        n.style.foreground = Some(Token::new(color::ON_SURFACE_MUTED));
        n.layout.shrink = 0.0;
        n
    })
}

/// One button of the path bar: the index of the path component it ends at (its key), its label and its folder.
#[derive(Clone)]
struct Crumb {
    index: usize,
    label: String,
    path: PathBuf,
}

/// The crumbs of `path`: one per component, except that the trash, the home folder and a mounted device (`device`) show
/// as one crumb each ("Trash", "Home") instead of the folders leading to them, as in Nautilus and Nemo.
fn crumbs_of(path: &Path, device: Option<NamedRoot>) -> Vec<Crumb> {
    let roots = mykrut_core::trash_io::trash_files_dirs()
        .into_iter()
        .map(|dir| (dir, tr("Trash").to_owned()))
        .chain(device)
        .chain(dirs::home_dir().map(|home| (home, tr("Home").to_owned())));
    let mut crumbs = Vec::new();
    let mut acc = PathBuf::new();
    let mut skip_to = 0;
    for (root, label) in roots {
        if path.starts_with(&root) {
            skip_to = root.components().count();
            crumbs.push(Crumb {
                index: skip_to.saturating_sub(1),
                label,
                path: root.clone(),
            });
            acc = root;
            break;
        }
    }
    for (index, component) in path.components().enumerate().skip(skip_to) {
        acc.push(component);
        let label = match component {
            Component::RootDir => "/".to_owned(),
            other => other.as_os_str().to_string_lossy().into_owned(),
        };
        crumbs.push(Crumb {
            index,
            label,
            path: acc.clone(),
        });
    }
    crumbs
}

/// What `fitting` was asked: the path, its device, the strip width (bits, `None` before the first layout) and the
/// language of the labels.
type FitKey = (PathBuf, Option<NamedRoot>, Option<u32>, crate::i18n::Language);
/// Remembered `fitting` results, enough for two panes with their trails.
const FIT_CACHE_LEN: usize = 8;

thread_local! {
    // the trash folders come from the mount table, too dear to read on every view build
    static FIT_CACHE: std::cell::RefCell<Vec<(FitKey, Vec<Crumb>, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The crumbs of `path` and how many of them the strip hides at the start.
fn fitting(path: &Path, device: Option<NamedRoot>, strip_width: Option<f32>) -> (Vec<Crumb>, usize) {
    let key: FitKey = (
        path.to_path_buf(),
        device.clone(),
        strip_width.map(f32::to_bits),
        crate::i18n::current(),
    );
    if let Some(hit) = FIT_CACHE.with_borrow(|cache| {
        cache
            .iter()
            .find(|(k, ..)| *k == key)
            .map(|(_, crumbs, hidden)| (crumbs.clone(), *hidden))
    }) {
        return hit;
    }
    let crumbs = crumbs_of(path, device);
    let max = strip_width.map_or(MAX_CRUMBS, |width| {
        let chars: Vec<usize> = crumbs.iter().map(|c| c.label.chars().count()).collect();
        crumbs_that_fit(&chars, width)
    });
    let hidden = crumbs.len().saturating_sub(max);
    FIT_CACHE.with_borrow_mut(|cache| {
        if cache.len() >= FIT_CACHE_LEN {
            cache.remove(0);
        }
        cache.push((key, crumbs.clone(), hidden));
    });
    (crumbs, hidden)
}

/// The framed strip around the crumbs; a press beside them edits the location as text.
fn path_box(cx: &ViewCx, crumbs: Vec<Element<Msg>>) -> Element<Msg> {
    let strip = row(cx, "crumb-strip", Space::Xs, crumbs).map_node(|mut n| {
        n.layout.gap = 0.0;
        n.layout.overflow_x = Overflow::Clip;
        n.layout.grow = 1.0;
        n.layout.basis = Dimension::Px(0.0);
        n
    });
    Element::container("breadcrumbs")
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(crate::palette::ROW_ALT)),
            border: Some(Token::new(color::BORDER)),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        })
        .on_pointer_down(move |_| Msg::EditPath)
        .child(strip)
}

/// Recent and Starred show files of many folders, so the folder left behind them is not the location.
fn collection_crumb(cx: &ViewCx, list: Collection) -> Element<Msg> {
    button(cx, "crumb-collection", list.place())
        .ghost()
        .with_icon(crate::icons::themed(
            "crumb-collection-icon",
            list.icon(),
            COLLECTION_ICON_PX,
        ))
        .on_press(Msg::Refresh)
}

impl FileManager {
    /// Breadcrumbs of the active tab.
    pub(crate) fn breadcrumbs(&self, cx: &ViewCx) -> Element<Msg> {
        let tab = self.tab();
        if let Some(list) = tab.collection() {
            let crumbs = vec![collection_crumb(cx, list)];
            return self.passed_by_tab(cx, path_box(cx, crumbs));
        }
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let here = tab.current.components().count();
        let strip_width = cx.size("crumb-strip").map(|strip| strip.width);
        // the crumbs ahead of the current folder give way first when the strip is too narrow
        let (components, hidden) = match fitting(&tab.trail, self.device_root(&tab.trail), strip_width) {
            (components, hidden)
                if tab.trail.starts_with(&tab.current)
                    && components
                        .iter()
                        .position(|c| c.index + 1 == here)
                        .is_some_and(|n| n >= hidden) =>
            {
                (components, hidden)
            }
            _ => fitting(&tab.current, self.device_root(&tab.current), strip_width),
        };
        for (n, crumb) in components.into_iter().enumerate() {
            if n + 1 < hidden {
                continue;
            }
            if n + 1 == hidden {
                crumbs.push(button(cx, "crumb-more", "...").ghost().on_press(Msg::Go(crumb.path)));
                continue;
            }
            let Crumb { index, label, path } = crumb;
            if !crumbs.is_empty() {
                crumbs.push(crumb_arrow(format!("crumb-arrow-{index}")));
            }
            let (menu, middle, target) = (path.clone(), path.clone(), path.clone());
            let button = button(cx, format!("crumb-{index}"), label);
            let ahead = index + 1 > here;
            let button = button
                .ghost()
                .on_press(Msg::Go(path))
                .on_context_menu(move |p| Msg::CrumbMenu(p.window_x, p.window_y, menu.clone()))
                .on_middle_press(move |_| Msg::OpenInBackgroundTab(middle.clone()))
                .map_node(|mut n| {
                    if ahead {
                        n.style.foreground = Some(Token::new(color::ON_SURFACE_MUTED));
                    } else if index + 1 == here {
                        for label in &mut n.children {
                            label.style.typography = Some(Token::new(typography::STRONG));
                        }
                    }
                    n
                });
            // Dragged files go into a crumb's folder like Nautilus' path bar takes them; the current one holds them.
            let button = if index + 1 == here {
                button
            } else {
                self.drop_spot(button, &target)
            };
            crumbs.push(button);
        }
        self.passed_by_tab(cx, path_box(cx, crumbs))
    }

    /// The line above a pane in split view: accented for the active one, where the keys and the toolbar act.
    pub(crate) fn pane_mark(&self, ti: usize) -> Element<Msg> {
        let fill = if ti == self.active {
            color::ACCENT
        } else {
            color::BORDER
        };
        Element::container(format!("t{ti}-pane-mark"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(PANE_MARK_PX),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(fill)),
                ..Style::default()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::crumbs_that_fit;

    #[test]
    fn as_many_crumbs_as_the_width_allows_with_room_for_the_ellipsis() {
        let chars = [1, 4, 8, 8, 6];
        assert_eq!(crumbs_that_fit(&chars, 2000.0), 5);
        assert_eq!(crumbs_that_fit(&chars, 260.0), 2);
        assert_eq!(crumbs_that_fit(&chars, 1.0), 1);
    }
}

impl FileManager {
    pub(crate) fn show_path_field(&mut self) {
        let tab = self.tab_mut();
        tab.editing_path = true;
        tab.path_text = tab.current.display().to_string();
        tab.suggest = crate::path_suggest::Suggestions::default();
    }

    /// Completes the folder name at the end of the location text.
    pub(crate) fn complete_path(&self) -> Task<Msg> {
        let (tab, hidden) = (self.tab(), self.show_hidden);
        let (id, typed) = (tab.id, tab.path_text.clone());
        let place = expand_home(&typed, dirs::home_dir().as_deref());
        crate::apart::run(place.into(), move |_| {
            let done = mykrut_core::completion::complete_path(&typed, dirs::home_dir().as_deref(), hidden);
            Msg::PathCompleted(id, typed, done)
        })
    }

    /// Takes the completion of `typed`, unless more was typed meanwhile, and puts the caret after it.
    pub(crate) fn path_completed(&mut self, id: u64, typed: &str, done: Option<PathCompletion>) -> Task<Msg> {
        let tab = self.tab_mut();
        if tab.id != id || !tab.editing_path || tab.path_text != typed {
            return Task::none();
        }
        let Some(done) = done else {
            self.status_note = Some(tr("No folder matches").to_owned());
            return Task::none();
        };
        let unchanged = done.text == tab.path_text;
        tab.path_text = done.text;
        let caret = tab.path_text.chars().count();
        self.status_note = (unchanged && done.candidates.len() > 1).then(|| {
            let mut names = done
                .candidates
                .iter()
                .take(SHOWN_CANDIDATES)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if done.candidates.len() > SHOWN_CANDIDATES {
                names.push_str(", ...");
            }
            names
        });
        Task::batch([Task::select_text(PATH_FIELD, caret, caret), self.suggest_path()])
    }
}

#[cfg(test)]
mod path_field_tests {
    use super::crumbs_of;

    #[test]
    fn the_home_folder_is_one_crumb_keyed_by_its_last_component() {
        let home = dirs::home_dir().unwrap();
        let depth = home.components().count();
        let crumbs = crumbs_of(&home.join("a/b"), None);
        let labels: Vec<&str> = crumbs.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Home", "a", "b"]);
        let indexes: Vec<usize> = crumbs.iter().map(|c| c.index).collect();
        assert_eq!(indexes, [depth - 1, depth, depth + 1]);
        assert_eq!(crumbs[0].path, home);
        let outside: Vec<String> = crumbs_of(std::path::Path::new("/usr/share"), None)
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(outside, ["/", "usr", "share"]);
    }
}
