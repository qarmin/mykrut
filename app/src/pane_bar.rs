use zelazo::app::{Element, Space, ViewCx};
use zelazo::ir::{Align, Dimension, Edges, LayoutStyle, Overflow};
use zelazo::widgets::{ElementExt, button, row, text_input};

use crate::list_view::pane_msg;
use crate::model::{FileManager, Msg};

/// Longer paths show `...` (a jump to the first hidden folder) and the last folders, so the end stays visible.
const MAX_CRUMBS: usize = 8;
const MAX_PANE_CRUMBS: usize = 3;

impl FileManager {
    /// Breadcrumbs of tab `ti`; `pre` is empty for the window toolbar and `t{ti}-` for a pane in split view.
    pub(crate) fn breadcrumbs(&self, cx: &ViewCx, ti: usize, pre: &str) -> Element<Msg> {
        let active = ti == self.active;
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let mut acc = std::path::PathBuf::new();
        let components: Vec<_> = self.tab_at(ti).current.components().collect();
        let max = if pre.is_empty() { MAX_CRUMBS } else { MAX_PANE_CRUMBS };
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
