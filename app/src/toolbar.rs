//! The toolbar of the window: navigation, the location, the view and what acts on the selection.

use std::path::Path;

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{CheckState, Token, tokens::color},
    widgets::{ElementExt, button, row, text_input, with_tooltip},
};

use crate::{
    history_menu::{Direction, opens_tab},
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    tab::ViewMode,
    text_fields::FieldMenu,
    view::fill,
};

const TOOL_ICON: u32 = 18;

/// The buttons that pick a view, as in Nemo.
const VIEWS: [(ViewMode, &str, &str); 3] = [
    (ViewMode::List, "view-as-list", "List"),
    (ViewMode::Grid, "view-as-grid", "Icons"),
    (ViewMode::Compact, "view-as-compact", "Compact"),
];

impl FileManager {
    pub(crate) fn icon_button(cx: &ViewCx, key: &str, icon: &str, tip: &str, enabled: bool, msg: Msg) -> Element<Msg> {
        let glyph = icons::mono(format!("{key}-icon"), icon, TOOL_ICON);
        let node = button(cx, key, tip.to_owned())
            .ghost()
            .disabled(!enabled)
            .icon_only::<Msg>(glyph);
        let node = if enabled { node.on_press(msg) } else { node };
        with_tooltip(cx, key, node, tip.to_owned())
    }

    /// A button that stays filled while what it stands for is on.
    fn toggle_button(cx: &ViewCx, key: &str, icon: &str, tip: &str, on: bool, msg: Msg) -> Element<Msg> {
        let glyph = icons::mono(format!("{key}-icon"), icon, TOOL_ICON);
        let node = button(cx, key, tip.to_owned())
            .ghost()
            .icon_only::<Msg>(glyph)
            .map_node(|mut node| {
                node.state.checked = Some(if on { CheckState::On } else { CheckState::Off });
                if on {
                    node.state.selected = true;
                    node.style.fill = Some(Token::new(color::SURFACE));
                }
                node
            })
            .on_press(msg);
        with_tooltip(cx, key, node, tip.to_owned())
    }

    pub(crate) fn toolbar(&self, cx: &ViewCx) -> Element<Msg> {
        let location = if self.tab().editing_path {
            let field = text_input(
                cx,
                crate::pane_bar::PATH_FIELD,
                tr("Location"),
                self.tab().path_text.clone(),
            )
            .build()
            .with_menu()
            .on_input(Msg::PathEdited)
            .on_submit(|text| Msg::PathSubmit(text.to_owned()));
            self.path_field(cx, crate::pane_bar::PATH_FIELD, field)
        } else {
            self.breadcrumbs(cx, self.active, "")
        };
        let has_selection = !self.tab().selected.is_empty();
        let tool = |key: &str, icon: &str, tip: &str, enabled: bool, msg: Msg| {
            Self::icon_button(cx, key, icon, tip, enabled, msg)
        };
        let mode = self.tab().mode;
        let views = VIEWS.map(|(view, key, label)| {
            Self::toggle_button(cx, key, view.icon(), tr(label), view == mode, Msg::SetViewMode(view))
        });
        let hidden = Self::toggle_button(
            cx,
            "hidden",
            "eye",
            tr("Show hidden files (Ctrl+H)"),
            self.show_hidden,
            Msg::ShowHidden(!self.show_hidden),
        );
        let buttons = [
            self.step_button(cx, self.active, "", Direction::Back, |msg| msg),
            self.step_button(cx, self.active, "", Direction::Forward, |msg| msg),
            opens_tab(
                tool("up", "up", tr("Up"), self.tab().can_go_up(), Msg::Up),
                self.tab().folder_above().map(Path::to_path_buf),
                |msg| msg,
            ),
            opens_tab(
                tool("home", "home", tr("Home"), true, Msg::Home),
                dirs::home_dir(),
                |msg| msg,
            ),
            tool("refresh", "refresh", tr("Refresh"), true, Msg::Refresh),
            fill(location),
        ]
        .into_iter()
        .chain(views)
        .chain([
            Self::toggle_button(
                cx,
                "split-btn",
                "view-dual",
                tr("Split view (F3)"),
                self.split.is_some(),
                Msg::ToggleSplit,
            ),
            hidden,
            tool("copy", "copy", tr("Copy"), has_selection, Msg::Copy),
            tool("cut", "cut", tr("Cut"), has_selection, Msg::Cut),
            tool("paste", "paste", tr("Paste"), true, Msg::Paste),
            tool("trash", "trash", tr("Move to trash"), has_selection, Msg::TrashSelected),
            tool("settings", "settings", tr("Settings (Ctrl+,)"), true, Msg::OpenSettings),
        ]);
        row(cx, "toolbar", Space::Xs, buttons)
    }
}
