use std::path::{Component, Path, PathBuf};

use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Size, Style, Token,
        tokens::{color, radius, typography},
    },
    widgets::{ElementExt, button, row, text_input},
};

use crate::{
    history_menu::Direction,
    i18n::tr,
    list_view::pane_msg,
    model::{FileManager, Msg},
    place_names::NamedRoot,
    search::Collection,
    text_fields::FieldMenu,
};

/// Key of the location field: alone in the window toolbar, after the `t{tab}-` prefix in a pane bar.
pub const PATH_FIELD: &str = "path";
/// How many candidate folders the status line names when Tab cannot decide.
const SHOWN_CANDIDATES: usize = 8;
/// Height of the line under a pane bar in split view, in the accent color for the active pane.
const PANE_MARK_PX: f32 = 2.0;

/// The focused node is a location field, of the toolbar or of a pane.
pub fn is_path_field(key: &str) -> bool {
    key.strip_suffix(PATH_FIELD)
        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('-'))
}

/// Longer paths show `...` (a jump to the first hidden folder) and the last folders, so the end stays visible. These
/// counts hold until the strip has been laid out once and its real width is known.
const MAX_CRUMBS: usize = 8;
const MAX_PANE_CRUMBS: usize = 3;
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

/// What `fitting` was asked: the path, its device, the strip width (bits, `None` before the first layout), the fallback
/// count and the language of the labels.
type FitKey = (PathBuf, Option<NamedRoot>, Option<u32>, usize, crate::i18n::Language);
/// Remembered `fitting` results, enough for the window toolbar and two panes with their trails.
const FIT_CACHE_LEN: usize = 8;

thread_local! {
    // the trash folders come from the mount table, too dear to read on every view build
    static FIT_CACHE: std::cell::RefCell<Vec<(FitKey, Vec<Crumb>, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The crumbs of `path` and how many of them the strip hides at the start.
fn fitting(path: &Path, device: Option<NamedRoot>, strip_width: Option<f32>, fallback: usize) -> (Vec<Crumb>, usize) {
    let key: FitKey = (
        path.to_path_buf(),
        device.clone(),
        strip_width.map(f32::to_bits),
        fallback,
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
    let max = strip_width.map_or(fallback, |width| {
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
fn path_box(cx: &ViewCx, ti: usize, active: bool, pre: &str, crumbs: Vec<Element<Msg>>) -> Element<Msg> {
    let strip = row(cx, &format!("{pre}crumb-strip"), Space::Xs, crumbs).map_node(|mut n| {
        n.layout.gap = 0.0;
        n.layout.overflow_x = Overflow::Clip;
        n.layout.grow = 1.0;
        n.layout.basis = Dimension::Px(0.0);
        n
    });
    Element::container(format!("{pre}breadcrumbs"))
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
        .on_pointer_down(move |_| pane_msg(active, ti, Msg::EditPath))
        .child(strip)
}

/// Recent and Starred show files of many folders, so the folder left behind them is not the location.
fn collection_crumb(cx: &ViewCx, ti: usize, active: bool, pre: &str, list: Collection) -> Element<Msg> {
    button(cx, format!("{pre}crumb-collection"), list.place())
        .ghost()
        .with_icon(crate::icons::themed(
            format!("{pre}crumb-collection-icon"),
            list.icon(),
            COLLECTION_ICON_PX,
        ))
        .on_press(pane_msg(active, ti, Msg::Refresh))
}

impl FileManager {
    /// Breadcrumbs of tab `ti`; `pre` is empty for the window toolbar and `t{ti}-` for a pane in split view.
    pub(crate) fn breadcrumbs(&self, cx: &ViewCx, ti: usize, pre: &str) -> Element<Msg> {
        let active = ti == self.active;
        let tab = self.tab_at(ti);
        if let Some(list) = tab.collection() {
            let crumbs = vec![collection_crumb(cx, ti, active, pre, list)];
            return self.passed_by_tab(cx, path_box(cx, ti, active, pre, crumbs));
        }
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let here = tab.current.components().count();
        let fallback = if pre.is_empty() { MAX_CRUMBS } else { MAX_PANE_CRUMBS };
        let strip_width = cx.size(&format!("{pre}crumb-strip")).map(|strip| strip.width);
        // the crumbs ahead of the current folder give way first when the strip is too narrow
        let (components, hidden) = match fitting(&tab.trail, self.device_root(&tab.trail), strip_width, fallback) {
            (components, hidden)
                if tab.trail.starts_with(&tab.current)
                    && components
                        .iter()
                        .position(|c| c.index + 1 == here)
                        .is_some_and(|n| n >= hidden) =>
            {
                (components, hidden)
            }
            _ => fitting(&tab.current, self.device_root(&tab.current), strip_width, fallback),
        };
        for (n, crumb) in components.into_iter().enumerate() {
            if n + 1 < hidden {
                continue;
            }
            if n + 1 == hidden {
                crumbs.push(button(cx, format!("{pre}crumb-more"), "...").ghost().on_press(pane_msg(
                    active,
                    ti,
                    Msg::Go(crumb.path),
                )));
                continue;
            }
            let Crumb { index, label, path } = crumb;
            if !crumbs.is_empty() {
                crumbs.push(crumb_arrow(format!("{pre}crumb-arrow-{index}")));
            }
            let (menu, middle, target) = (path.clone(), path.clone(), path.clone());
            let button = button(cx, format!("{pre}crumb-{index}"), label);
            let ahead = index + 1 > here;
            let button = button
                .ghost()
                .on_press(pane_msg(active, ti, Msg::Go(path)))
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
        self.passed_by_tab(cx, path_box(cx, ti, active, pre, crumbs))
    }

    /// The navigation row above a pane in split view: back, forward, up and the location of that pane's tab.
    pub(crate) fn pane_bar(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let (tab, active, pre) = (self.tab_at(ti), ti == self.active, format!("t{ti}-"));
        let location = if active && tab.editing_path {
            let key = format!("{pre}{PATH_FIELD}");
            let field = text_input(cx, &key, tr("Location"), tab.path_text.clone())
                .build()
                .with_menu()
                .on_input(Msg::PathEdited)
                .on_submit(|text| Msg::PathSubmit(text.to_owned()));
            self.path_field(cx, &key, field)
        } else {
            self.breadcrumbs(cx, ti, &pre)
        };
        let button = |name: &str, icon: &str, tip: &str, enabled: bool, msg: Msg| {
            Self::icon_button(
                cx,
                &format!("{pre}{name}"),
                icon,
                tip,
                enabled,
                pane_msg(active, ti, msg),
            )
        };
        let bar = row(
            cx,
            &format!("{pre}pane-bar"),
            Space::Xs,
            [
                self.step_button(cx, ti, &pre, Direction::Back, move |msg| pane_msg(active, ti, msg)),
                self.step_button(cx, ti, &pre, Direction::Forward, move |msg| pane_msg(active, ti, msg)),
                self.opens_tab(
                    cx,
                    button("up", "up", tr("Up"), tab.can_go_up(), Msg::Up),
                    tab.folder_above().map(Path::to_path_buf),
                    move |msg| pane_msg(active, ti, msg),
                ),
                crate::view::fill(location),
                button("view", tab.mode.icon(), tr("Toggle grid view"), true, Msg::ToggleView),
            ],
        );
        let bar = crate::palette::surface(bar, crate::palette::BAR, Edges::symmetric(2.0, 2.0)).map_node(|mut n| {
            n.layout.overflow_x = Overflow::Clip;
            n
        });
        // Nemo greys the inactive pane's bar; a line under the active one says where keys and the toolbar act.
        let mark = Element::container(format!("{pre}pane-mark"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(PANE_MARK_PX),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(if active { color::ACCENT } else { color::BORDER })),
                ..Style::default()
            });
        Element::container(format!("{pre}pane-head"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(bar)
            .child(mark)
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

    /// Completes the folder name at the end of the location text and puts the caret after it.
    pub(crate) fn complete_path(&mut self) -> Task<Msg> {
        let home = dirs::home_dir();
        let hidden = self.show_hidden;
        let tab = self.tab_mut();
        let Some(done) = mykrut_core::completion::complete_path(&tab.path_text, home.as_deref(), hidden) else {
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
        let pane_key = format!("t{}-{PATH_FIELD}", self.active);
        Task::batch([
            Task::select_text(PATH_FIELD, caret, caret),
            Task::select_text(pane_key, caret, caret),
            self.suggest_path(),
        ])
    }
}

#[cfg(test)]
mod path_field_tests {
    use super::{crumbs_of, is_path_field};

    #[test]
    fn location_fields_are_told_apart_from_other_keys() {
        assert!(is_path_field("path"));
        assert!(is_path_field("t1-path"));
        assert!(!is_path_field("xpath"));
        assert!(!is_path_field("dialog-name"));
    }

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
