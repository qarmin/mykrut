use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, LayoutStyle, Overflow},
    widgets::{ElementExt, button, row, text_input},
};

use crate::{
    list_view::pane_msg,
    model::{FileManager, Msg},
};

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

impl FileManager {
    /// Breadcrumbs of tab `ti`; `pre` is empty for the window toolbar and `t{ti}-` for a pane in split view.
    pub(crate) fn breadcrumbs(&self, cx: &ViewCx, ti: usize, pre: &str) -> Element<Msg> {
        let active = ti == self.active;
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let mut acc = std::path::PathBuf::new();
        let components: Vec<_> = self.tab_at(ti).current.components().collect();
        let fallback = if pre.is_empty() { MAX_CRUMBS } else { MAX_PANE_CRUMBS };
        let max = cx.size(&format!("{pre}crumb-strip")).map_or(fallback, |strip| {
            let chars: Vec<usize> = components
                .iter()
                .map(|c| c.as_os_str().to_string_lossy().chars().count())
                .collect();
            crumbs_that_fit(&chars, strip.width)
        });
        let hidden = components.len().saturating_sub(max);
        for (i, component) in components.into_iter().enumerate() {
            acc.push(component);
            if i + 1 < hidden {
                continue;
            }
            if i + 1 == hidden {
                crumbs.push(
                    button(cx, &format!("{pre}crumb-more"), "...")
                        .ghost()
                        .on_press(pane_msg(active, ti, Msg::Go(acc.clone()))),
                );
                continue;
            }
            let label = match component {
                std::path::Component::RootDir => "/".to_owned(),
                other => other.as_os_str().to_string_lossy().into_owned(),
            };
            crumbs.push(button(cx, &format!("{pre}crumb-{i}"), label).ghost().on_press(pane_msg(
                active,
                ti,
                Msg::Go(acc.clone()),
            )));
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
            text_input(cx, &format!("{pre}path"), "Location", tab.path_text.clone())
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
                button("back", "back", "Back", !tab.back.is_empty(), Msg::Back),
                button("forward", "forward", "Forward", !tab.forward.is_empty(), Msg::Forward),
                button("up", "up", "Up", tab.can_go_up(), Msg::Up),
                crate::view::fill(location),
                button(
                    "view",
                    if tab.mode == crate::tab::ViewMode::List {
                        "view-list"
                    } else {
                        "view-grid-medium"
                    },
                    "Toggle grid view",
                    true,
                    Msg::ToggleView,
                ),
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
