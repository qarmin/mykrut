use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Align, Dimension, Edges, LayoutStyle, Overflow, Token, tokens::color},
    widgets::{ElementExt, button, row, text_input},
};

use crate::{
    i18n::tr,
    list_view::pane_msg,
    model::{FileManager, Msg},
};

/// Key of the location field: alone in the window toolbar, after the `t{tab}-` prefix in a pane bar.
pub const PATH_FIELD: &str = "path";
/// How many candidate folders the status line names when Tab cannot decide.
const SHOWN_CANDIDATES: usize = 8;

/// The focused node is a location field, of the toolbar or of a pane.
pub fn is_path_field(key: &str) -> bool {
    key.strip_suffix(PATH_FIELD)
        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('-'))
}

/// Longer paths show `...` (a jump to the first hidden folder) and the last folders, so the end stays visible. These
/// counts hold until the strip has been laid out once and its real width is known.
const MAX_CRUMBS: usize = 8;
const MAX_PANE_CRUMBS: usize = 3;
/// Estimated width of a crumb: its characters plus the button padding and the gap to the next one.
const CRUMB_CHAR_PX: f32 = 7.5;
const CRUMB_PAD_PX: f32 = 24.0;
const MORE_CRUMB_PX: f32 = 48.0;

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

/// The components of `path` and how many of them the strip hides at the start.
fn fitting(
    path: &std::path::Path,
    strip_width: Option<f32>,
    fallback: usize,
) -> (Vec<std::path::Component<'_>>, usize) {
    let components: Vec<_> = path.components().collect();
    let max = strip_width.map_or(fallback, |width| {
        let chars: Vec<usize> = components
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().chars().count())
            .collect();
        crumbs_that_fit(&chars, width)
    });
    let hidden = components.len().saturating_sub(max);
    (components, hidden)
}

impl FileManager {
    /// Breadcrumbs of tab `ti`; `pre` is empty for the window toolbar and `t{ti}-` for a pane in split view.
    pub(crate) fn breadcrumbs(&self, cx: &ViewCx, ti: usize, pre: &str) -> Element<Msg> {
        let active = ti == self.active;
        let tab = self.tab_at(ti);
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let mut acc = std::path::PathBuf::new();
        let here = tab.current.components().count();
        let fallback = if pre.is_empty() { MAX_CRUMBS } else { MAX_PANE_CRUMBS };
        let strip_width = cx.size(&format!("{pre}crumb-strip")).map(|strip| strip.width);
        // the crumbs ahead of the current folder give way first when the strip is too narrow
        let (components, hidden) = match fitting(&tab.trail, strip_width, fallback) {
            (components, hidden) if hidden < here && tab.trail.starts_with(&tab.current) => (components, hidden),
            _ => fitting(&tab.current, strip_width, fallback),
        };
        for (i, component) in components.into_iter().enumerate() {
            acc.push(component);
            if i + 1 < hidden {
                continue;
            }
            if i + 1 == hidden {
                crumbs.push(button(cx, format!("{pre}crumb-more"), "...").ghost().on_press(pane_msg(
                    active,
                    ti,
                    Msg::Go(acc.clone()),
                )));
                continue;
            }
            let label = match component {
                std::path::Component::RootDir => "/".to_owned(),
                other => other.as_os_str().to_string_lossy().into_owned(),
            };
            let (menu, middle) = (acc.clone(), acc.clone());
            let crumb = button(cx, format!("{pre}crumb-{i}"), label);
            let ahead = i + 1 > here;
            let crumb = if i + 1 == here {
                crumb.secondary()
            } else {
                crumb.ghost()
            };
            let crumb = crumb
                .on_press(pane_msg(active, ti, Msg::Go(acc.clone())))
                .on_context_menu(move |p| Msg::CrumbMenu(p.window_x, p.window_y, menu.clone()))
                .on_middle_press(move |_| Msg::OpenInBackgroundTab(middle.clone()))
                .map_node(|mut n| {
                    if ahead {
                        n.style.foreground = Some(Token::new(color::ON_SURFACE_MUTED));
                    }
                    n
                });
            crumbs.push(crumb);
        }
        let strip = row(cx, &format!("{pre}crumb-strip"), Space::Xs, crumbs).map_node(|mut n| {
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
            .on_pointer_down(move |_| pane_msg(active, ti, Msg::EditPath))
            .child(strip)
    }

    /// The navigation row above a pane in split view: back, forward, up and the location of that pane's tab.
    pub(crate) fn pane_bar(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        let (tab, active, pre) = (self.tab_at(ti), ti == self.active, format!("t{ti}-"));
        let location = if active && tab.editing_path {
            text_input(cx, &format!("{pre}{PATH_FIELD}"), tr("Location"), tab.path_text.clone())
                .build()
                .on_input(Msg::PathEdited)
                .on_submit(|text| Msg::PathSubmit(text.to_owned()))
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
                button("back", "back", tr("Back"), !tab.back.is_empty(), Msg::Back),
                button(
                    "forward",
                    "forward",
                    tr("Forward"),
                    !tab.forward.is_empty(),
                    Msg::Forward,
                ),
                button("up", "up", tr("Up"), tab.can_go_up(), Msg::Up),
                crate::view::fill(location),
                button("view", tab.mode.icon(), tr("Toggle grid view"), true, Msg::ToggleView),
            ],
        );
        bar.map_node(|mut n| {
            n.layout.padding = Edges::symmetric(2.0, 2.0);
            n.layout.overflow_x = Overflow::Clip;
            n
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
        assert_eq!(crumbs_that_fit(&chars, 210.0), 2);
        assert_eq!(crumbs_that_fit(&chars, 1.0), 1);
    }
}

impl FileManager {
    /// Completes the folder name at the end of the location text and puts the caret after it.
    pub(crate) fn complete_path(&mut self) -> Task<Msg> {
        let home = dirs::home_dir();
        let hidden = self.show_hidden;
        let tab = self.tab_mut();
        let Some(done) = mykrut_core::completion::complete_path(&tab.path_text, home.as_deref(), hidden) else {
            self.status_note = Some("No folder matches".to_owned());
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
        ])
    }
}

#[cfg(test)]
mod path_field_tests {
    use super::is_path_field;

    #[test]
    fn location_fields_are_told_apart_from_other_keys() {
        assert!(is_path_field("path"));
        assert!(is_path_field("t1-path"));
        assert!(!is_path_field("xpath"));
        assert!(!is_path_field("dialog-name"));
    }
}
