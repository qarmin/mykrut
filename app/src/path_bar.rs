use std::path::{Component, Path, PathBuf};

use mykrut_core::completion::PathCompletion;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{
        Align, Dimension, LayoutStyle, Overflow, Room, Size, Style, TextOverflow, Token,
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
const CRUMB_ARROW_PX: u32 = 12;
const COLLECTION_ICON_PX: u32 = 16;
const MORE_CRUMB: &str = "crumb-more";

/// How many of the last crumbs of these `widths` fit in `width`, leaving room for `...` of the width `more` when some
/// are hidden; at least one.
fn crumbs_that_fit(widths: &[f32], more: f32, width: f32) -> usize {
    if widths.iter().sum::<f32>() <= width {
        return widths.len();
    }
    let mut used = 0.0;
    let mut fit = 0;
    for (taken, crumb) in widths.iter().rev().enumerate() {
        if used + crumb + more > width {
            break;
        }
        used += crumb;
        fit = taken + 1;
    }
    fit.max(1)
}

fn more_crumb(cx: &ViewCx, first_hidden: PathBuf) -> Element<Msg> {
    button(cx, MORE_CRUMB, "...").ghost().on_press(Msg::Go(first_hidden))
}

/// The button of a crumb; the name of the current folder is bold.
fn crumb_button(cx: &ViewCx, crumb: &Crumb, current: bool) -> Element<Msg> {
    button(cx, format!("crumb-{}", crumb.index), crumb.label.as_str())
        .ghost()
        .on_press(Msg::Go(crumb.path.clone()))
        .map_node(|mut n| {
            if current {
                for label in &mut n.children {
                    label.style.typography = Some(Token::new(typography::STRONG));
                }
            }
            n
        })
}

/// Lets the only crumb left get narrower than its name.
fn cut_to_room(button: Element<Msg>) -> Element<Msg> {
    button.map_node(|mut n| {
        n.layout.min_size.width = Dimension::Px(0.0);
        n.layout.shrink = 1.0;
        for label in &mut n.children {
            label.style = std::mem::take(&mut label.style).text_overflow(TextOverflow::Ellipsis);
            label.layout.min_size.width = Dimension::Px(0.0);
            label.layout.shrink = 1.0;
        }
        n
    })
}

/// The width of a crumb with the arrow before it, `None` without a text engine.
fn crumb_width(cx: &ViewCx, crumb: &Crumb, current: bool) -> Option<f32> {
    let button = cx.measure(&crumb_button(cx, crumb, current), Room::Unlimited)?;
    let arrow = cx.measure(&crumb_arrow(format!("crumb-arrow-{}", crumb.index)), Room::Unlimited)?;
    Some(button.width + arrow.width)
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

/// What `fitting` was asked: the path, how many components the current folder has, its device, the strip width (bits,
/// `None` before the first layout) and the language of the labels.
type FitKey = (PathBuf, usize, Option<NamedRoot>, Option<u32>, crate::i18n::Language);
/// Remembered `fitting` results, enough for two panes with their trails.
const FIT_CACHE_LEN: usize = 8;

thread_local! {
    // the trash folders come from the mount table, too dear to read on every view build
    static FIT_CACHE: std::cell::RefCell<Vec<(FitKey, Vec<Crumb>, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The crumbs of `path`, whose first `here` components are the current folder, and how many of them the strip hides at
/// the start.
fn fitting(
    cx: &ViewCx,
    path: &Path,
    here: usize,
    device: Option<NamedRoot>,
    strip_width: Option<f32>,
) -> (Vec<Crumb>, usize) {
    let key: FitKey = (
        path.to_path_buf(),
        here,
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
    let widths = || {
        crumbs
            .iter()
            .map(|c| crumb_width(cx, c, c.index + 1 == here))
            .collect::<Option<Vec<_>>>()
    };
    let max = strip_width
        .and_then(|width| {
            let more = cx.measure(&more_crumb(cx, PathBuf::new()), Room::Unlimited)?.width;
            Some(crumbs_that_fit(&widths()?, more, width))
        })
        .unwrap_or(MAX_CRUMBS);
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
        let (components, hidden) = match fitting(cx, &tab.trail, here, self.device_root(&tab.trail), strip_width) {
            (components, hidden)
                if tab.trail.starts_with(&tab.current)
                    && components
                        .iter()
                        .position(|c| c.index + 1 == here)
                        .is_some_and(|n| n >= hidden) =>
            {
                (components, hidden)
            }
            _ => fitting(cx, &tab.current, here, self.device_root(&tab.current), strip_width),
        };
        let alone = hidden + 1 == components.len();
        for (n, crumb) in components.into_iter().enumerate() {
            if n + 1 < hidden {
                continue;
            }
            if n + 1 == hidden {
                crumbs.push(more_crumb(cx, crumb.path));
                continue;
            }
            let index = crumb.index;
            if !crumbs.is_empty() {
                crumbs.push(crumb_arrow(format!("crumb-arrow-{index}")));
            }
            let ahead = index + 1 > here;
            let button = crumb_button(cx, &crumb, index + 1 == here);
            let button = if alone { cut_to_room(button) } else { button };
            let target = crumb.path;
            let (menu, middle) = (target.clone(), target.clone());
            let button = button
                .on_context_menu(move |p| Msg::CrumbMenu(p.window_x, p.window_y, menu.clone()))
                .on_middle_press(move |_| Msg::OpenInBackgroundTab(middle.clone()))
                .map_node(|mut n| {
                    if ahead {
                        n.style.foreground = Some(Token::new(color::ON_SURFACE_MUTED));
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
        let widths = [40.0, 70.0, 100.0, 100.0, 80.0];
        assert_eq!(crumbs_that_fit(&widths, 50.0, 390.0), 5);
        assert_eq!(crumbs_that_fit(&widths, 50.0, 389.0), 3);
        assert_eq!(crumbs_that_fit(&widths, 50.0, 230.0), 2);
        assert_eq!(crumbs_that_fit(&widths, 50.0, 1.0), 1);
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
