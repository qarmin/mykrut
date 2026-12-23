use zelazo::{
    app::{App, Element, Key, Space, Task, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, State, Style, Token, tokens::color,
    },
    widgets::{
        ElementExt, Split, button, checkbox, muted, row, separator, slider, split_view, text_input, with_tooltip,
    },
};

use crate::{
    format_util::human_size,
    grid_view::grid_key,
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    nav::Nav,
    palette::{BAR, SIDEBAR, surface},
    tab::ViewMode,
};

pub const ROW_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT_RANGE: (f32, f32) = (20.0, 56.0);
pub const ITEM_SIZE_RANGE: (f32, f32) = (64.0, 256.0);
const ZOOM_SLIDER_WIDTH: f32 = 120.0;
pub fn files_key(ti: usize) -> String {
    format!("files-{ti}")
}
/// The split of the sidebar and the panes; its height is what the sidebar has.
pub const BODY_KEY: &str = "body";
const TOOL_ICON: u32 = 18;
const MIN_PANE: f32 = 220.0;
/// The + at the end of the tab strip.
pub const NEW_TAB_BUTTON: &str = "new-tab-button";

fn tab_style(selected: bool) -> Style {
    let (fill, border) = if selected {
        (color::SURFACE_VARIANT, Some(Token::new(color::BORDER)))
    } else {
        (color::GHOST, None)
    };
    Style {
        fill: Some(Token::new(fill)),
        border,
        radius: Some(Token::new(zelazo::ir::tokens::radius::SM)),
        foreground: Some(Token::new(if selected {
            color::ON_SURFACE
        } else {
            color::ON_SURFACE_MUTED
        })),
        ..Style::default()
    }
}

pub fn fixed(width: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Auto,
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

pub fn fill<Msg>(element: Element<Msg>) -> Element<Msg> {
    element.map_node(|mut node| {
        node.layout.grow = 1.0;
        node.layout.basis = Dimension::Px(0.0);
        node.layout.min_size = Size {
            width: Dimension::Px(0.0),
            height: Dimension::Px(0.0),
        };
        node
    })
}

impl App for FileManager {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let task = Task::batch([self.apply(msg), self.follow_tree()]);
        let title = format!("{} - mykrut", self.tab().current.display());
        if title == self.window_title {
            return task;
        }
        self.window_title.clone_from(&title);
        Task::batch([task, Task::set_title(title)])
    }

    fn window_focused(&self, focused: bool) -> Option<Msg> {
        Some(Msg::WindowFocused(focused))
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        zelazo::widgets::window_frame(cx, &self.window_title, self.root(cx), Msg::Frame)
    }
}

impl FileManager {
    fn root(&self, cx: &ViewCx) -> Element<Msg> {
        self.note_window_size(cx);
        let typing = cx.focused().is_some_and(|f| f.takes_text);
        let in_path = cx.focused().is_some_and(|f| crate::pane_bar::is_path_field(f.key));
        let in_tree = cx.focused().is_some_and(|f| f.key == crate::side_tree::TREE_KEY);
        let nav = self.nav_geometry(cx);
        let body = if self.show_sidebar {
            split_view(
                BODY_KEY,
                Split::Horizontal,
                self.sidebar_px,
                self.sidebar(cx),
                fill(self.files_and_details(cx)),
            )
            .limits(120.0, 500.0)
            .on_resize(Msg::SidebarResize)
        } else {
            self.files_and_details(cx)
        };
        let (xs, sm) = (cx.space(Space::Xs), cx.space(Space::Sm));
        let bar = |element: Element<Msg>, bottom: f32| {
            let padding = Edges {
                top: xs,
                bottom,
                left: sm,
                right: sm,
            };
            surface(element, BAR, padding)
        };
        let mut root = Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(color::BACKGROUND)),
                ..Style::default()
            })
            .with_children(self.show_menu_bar.then(|| bar(self.menu_bar(cx), 0.0)))
            .with_children((self.tabs.len() > 1).then(|| bar(self.tab_strip(cx), 0.0)))
            .with_children([bar(self.toolbar(cx), xs), separator("toolbar-rule")])
            .with_children(self.is_root.then(|| {
                zelazo::widgets::error_text("root-warning", tr("Running as root: changes affect the whole system"))
            }))
            .with_children(self.tab().search.is_some().then(|| bar(self.search_bar(cx), xs)))
            .child(fill(body))
            .with_children(self.transfer_panel(cx).map(|panel| bar(panel, xs)))
            .with_children(self.chooser_bar(cx).map(|chooser| bar(chooser, xs)))
            .child(separator("status-rule"))
            .child(surface(self.status_bar(cx), SIDEBAR, Edges::symmetric(xs, sm)))
            .on_shortcut(move |key, modifiers| {
                if key == Key::Tab && !modifiers.ctrl {
                    return (in_path && !modifiers.shift).then_some(Msg::CompletePath);
                }
                let editing_key = matches!(
                    key,
                    Key::Delete | Key::Backspace | Key::Enter | Key::Char(_) | Key::Home | Key::End | Key::Space
                );
                if typing && editing_key && !modifiers.ctrl {
                    return None;
                }
                if typing && matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
                    return None;
                }
                let tree_key = matches!(
                    key,
                    Key::Up
                        | Key::Down
                        | Key::Left
                        | Key::Right
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Enter
                        | Key::Space
                );
                if in_tree && tree_key && !modifiers.ctrl && !modifiers.alt {
                    return None;
                }
                Some(Msg::Shortcut(key, modifiers, nav))
            });
        if self.menu.as_ref().is_some_and(|m| m.key.is_none()) {
            root = root.child(self.context_menu(cx));
        }
        if let Some(dialog) = self.dialog.as_ref().filter(|_| self.rename_anchor().is_none()) {
            root = root.child(self.dialog(cx, dialog));
        }
        if self.settings_open {
            root = root.child(self.settings_dialog(cx));
        }
        if let Some(props) = &self.properties {
            root = root.child(self.properties_dialog(cx, props));
        }
        if let Some(preview) = &self.preview {
            root = root.child(Self::preview_dialog(cx, preview));
        }
        if let Some(state) = &self.open_with {
            root = root.child(Self::open_with_dialog(cx, state));
        }
        if let Some(pick) = &self.folder_pick {
            root = root.child(self.folder_pick_dialog(cx, pick));
        }
        if let Some(transfer) = self.conflicting() {
            root = root.child(self.conflict_dialog(cx, transfer));
        }
        root
    }

    fn nav_geometry(&self, cx: &ViewCx) -> Nav {
        match self.tab().mode {
            ViewMode::List => {
                let viewport = cx.viewport(&files_key(self.active)).map_or(400.0, |s| s.height);
                Nav {
                    page: ((viewport / self.row_px) as usize).saturating_sub(2).max(1),
                    cols: 1,
                }
            }
            ViewMode::Grid | ViewMode::Compact => {
                let cols = self.grid_columns(cx, self.active);
                let viewport = cx.viewport(&grid_key(self.active)).map_or(400.0, |s| s.height);
                let rows = ((viewport / self.cells_for(cx, self.active).height()) as usize)
                    .saturating_sub(1)
                    .max(1);
                Nav {
                    page: rows * cols,
                    cols,
                }
            }
        }
    }

    fn files(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        match self.tab_at(ti).mode {
            ViewMode::List => self.list(cx, ti),
            ViewMode::Grid | ViewMode::Compact => self.grid(cx, ti),
        }
    }

    fn files_and_details(&self, cx: &ViewCx) -> Element<Msg> {
        if !self.show_details {
            return self.panes(cx);
        }
        Element::container("files-and-details")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                gap: cx.space(Space::Xs),
                ..LayoutStyle::default()
            })
            .with_children([fill(self.panes(cx)), self.details_pane(cx)])
    }

    fn panes(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(pair) = self.split else {
            // A slot that outlives the tab in it: files dragged onto a tab label that springs open keep a node
            // to finish their drag on when the pressed row goes away with the old tab.
            let ti = self.active;
            let slot = Element::container("files-slot")
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    ..LayoutStyle::default()
                })
                .child(fill(self.files(cx, ti)))
                .with_children(self.type_ahead_chip(ti))
                // not on the window root: a listener there kept the toolbar tooltips from showing (zelazo)
                .on_nav_press(|press| history_step(press.button));
            return crate::band::pane_drag(slot, true, ti, self.pane_geometry(cx, ti), Self::pane_width(cx, ti));
        };
        let active = self.active;
        let panes = pair.map(|ti| {
            let header = self.pane_bar(cx, ti);
            let body = Element::container(format!("pane-{ti}"))
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    overflow_x: Overflow::Clip,
                    ..LayoutStyle::default()
                })
                .child(header)
                .child(fill(self.files(cx, ti)))
                .with_children(self.type_ahead_chip(ti))
                .on_nav_press(move |press| crate::list_view::pane_msg(ti == active, ti, history_step(press.button)));
            fill(body)
        });
        let total = cx.size("split-panes").map_or(700.0, |s| s.width);
        let [left, right] = panes;
        // Both panes shrink alike once the files area is narrower than two minimal panes (big text, details pane).
        let min = MIN_PANE.min(total / 2.0);
        split_view("split-panes", Split::Horizontal, total * self.split_ratio, left, right)
            .limits(min, (total - min).max(min))
            .on_resize(move |px| Msg::SplitResize(px / total))
    }

    pub(crate) fn icon_button(cx: &ViewCx, key: &str, icon: &str, tip: &str, enabled: bool, msg: Msg) -> Element<Msg> {
        let glyph = icons::mono(format!("{key}-icon"), icon, TOOL_ICON);
        let node = button(cx, key, tip.to_owned())
            .ghost()
            .disabled(!enabled)
            .icon_only::<Msg>(glyph);
        let node = if enabled { node.on_press(msg) } else { node };
        with_tooltip(cx, key, node, tip.to_owned())
    }

    /// Where each tab starts and how wide it is, from the last layout (empty before the first frame).
    fn tab_spans(&self, cx: &ViewCx) -> Vec<(f32, f32)> {
        let gap = cx.space(Space::Xs);
        let mut x = 0.0;
        (0..self.tabs.len())
            .map(|i| {
                let width = cx.size(&format!("tab-{i}")).map_or(0.0, |s| s.width);
                let span = (x, width);
                x += width + gap;
                span
            })
            .collect()
    }

    fn tab_strip(&self, cx: &ViewCx) -> Element<Msg> {
        /// A long folder name loses its middle past this width instead of pushing the other tabs away.
        const TAB_LABEL_MAX: f32 = 200.0;
        let many = self.tabs.len() > 1;
        let mut items: Vec<Element<Msg>> = Vec::new();
        for (i, tab) in self.tabs.iter().enumerate() {
            let selected = i == self.active;
            let key = format!("tab-{i}");
            let mut style = tab_style(selected);
            if self.drop_tab == Some(i) && !selected {
                style.border = Some(Token::new(zelazo::ir::tokens::color::ACCENT));
            }
            let mut label = Element::new(key.as_str(), Role::Tab)
                .named(tab.title())
                .state(State {
                    selected,
                    ..State::default()
                })
                .layout(LayoutStyle {
                    direction: FlexDirection::Row,
                    align_items: Align::Center,
                    gap: cx.space(Space::Xs),
                    padding: Edges::symmetric(4.0, cx.space(Space::Md)),
                    ..LayoutStyle::default()
                })
                .style(style)
                .child(icons::themed(format!("{key}-icon"), self.place_icon(&tab.current), 16))
                .child(
                    Element::text(format!("{key}-label"), tab.title())
                        .ellipsis_middle()
                        .map_node(|mut n| {
                            n.layout.max_size.width = Dimension::Px(TAB_LABEL_MAX);
                            n
                        }),
                )
                .on_press(Msg::SelectTab(i))
                .on_hover(move |over| Msg::TabHover { tab: i, over });
            if many {
                label = label
                    .on_drag(|_| Msg::Nop)
                    .on_drop(tab_drop_handler(i, self.tab_spans(cx)))
                    .on_middle_press(move |_| Msg::CloseTab(i))
                    .on_context_menu(move |p| Msg::TabMenu(p.window_x, p.window_y, i));
                let close = Element::new(format!("{key}-close"), Role::Button)
                    .named(tr("Close tab"))
                    .layout(LayoutStyle {
                        padding: Edges::all(2.0),
                        ..LayoutStyle::default()
                    })
                    .child(icons::mono::<Msg>(format!("{key}-close-icon"), "close", 12))
                    .on_press(Msg::CloseTab(i));
                label = label.child(close);
            }
            items.push(label);
        }
        // not a toolbar-sized button: the strip keeps the height of its tabs
        let plus = Element::new(NEW_TAB_BUTTON, Role::Button)
            .named(tr("New tab"))
            .layout(LayoutStyle {
                padding: Edges::all(6.0),
                ..LayoutStyle::default()
            })
            .style(tab_style(false))
            .child(icons::mono::<Msg>(format!("{NEW_TAB_BUTTON}-icon"), "add", 16))
            .on_press(Msg::NewTab);
        items.push(with_tooltip(cx, NEW_TAB_BUTTON, plus, tr("New tab").to_owned()));
        row(cx, "tab-strip", Space::Xs, items)
            .map_node(|mut node| {
                node.role = Role::TabList;
                node
            })
            .on_scroll(|_, y| Msg::CycleTab(y > 0.0))
    }

    fn toolbar(&self, cx: &ViewCx) -> Element<Msg> {
        let location = if self.tab().editing_path {
            let field = text_input(
                cx,
                crate::pane_bar::PATH_FIELD,
                tr("Location"),
                self.tab().path_text.clone(),
            )
            .build()
            .on_input(Msg::PathEdited)
            .on_submit(|text| Msg::PathSubmit(text.to_owned()));
            self.path_field(cx, crate::pane_bar::PATH_FIELD, field)
        } else {
            self.breadcrumbs(cx, self.active, "")
        };
        let hidden = checkbox(cx, "hidden", tr("Hidden"), self.show_hidden).on_toggle(Msg::ShowHidden);
        let has_selection = !self.tab().selected.is_empty();
        row(
            cx,
            "toolbar",
            Space::Xs,
            [
                self.step_button(cx, self.active, "", crate::history_menu::Direction::Back, |msg| msg),
                self.step_button(cx, self.active, "", crate::history_menu::Direction::Forward, |msg| msg),
                Self::icon_button(cx, "up", "up", tr("Up"), self.tab().can_go_up(), Msg::Up),
                Self::icon_button(cx, "home", "home", tr("Home"), true, Msg::Home),
                Self::icon_button(cx, "refresh", "refresh", tr("Refresh"), true, Msg::Refresh),
                fill(location),
                Self::icon_button(
                    cx,
                    "view",
                    self.tab().mode.toggled().icon(),
                    tr("Toggle grid view (Ctrl+G)"),
                    true,
                    Msg::ToggleView,
                ),
                Self::icon_button(
                    cx,
                    "split-btn",
                    "view-dual",
                    tr("Split view (F3)"),
                    true,
                    Msg::ToggleSplit,
                ),
                Self::icon_button(
                    cx,
                    "settings",
                    "settings",
                    tr("Settings (Ctrl+,)"),
                    true,
                    Msg::OpenSettings,
                ),
                Self::icon_button(cx, "copy", "copy", tr("Copy"), has_selection, Msg::Copy),
                Self::icon_button(cx, "cut", "cut", tr("Cut"), has_selection, Msg::Cut),
                Self::icon_button(cx, "paste", "paste", tr("Paste"), true, Msg::Paste),
                Self::icon_button(
                    cx,
                    "trash",
                    "delete",
                    tr("Move to trash"),
                    has_selection,
                    Msg::TrashSelected,
                ),
                hidden,
            ],
        )
    }

    fn status_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let free = self.tab().free_space.map_or_else(String::new, |d| {
            crate::i18n::trf(
                "{free} free of {total}",
                &[("free", &human_size(d.free)), ("total", &human_size(d.total))],
            )
        });
        let free = muted("status-free", free);
        row(
            cx,
            "status-bar",
            Space::Md,
            [
                fill(muted("status", self.status()).ellipsis()),
                self.cancel_delete_button(cx),
                self.undo_offer_button(cx),
                self.history_button(cx),
                free,
                self.zoom_slider(cx),
            ],
        )
    }

    /// Opens the finished transfers; an empty slot until the first one finished.
    fn history_button(&self, cx: &ViewCx) -> Element<Msg> {
        if self.transfer_history.is_empty() {
            return Element::container("status-history");
        }
        button(
            cx,
            "status-history",
            crate::i18n::trf(
                "Transfers ({count})",
                &[("count", &self.transfer_history.len().to_string())],
            ),
        )
        .ghost()
        .on_press(Msg::ShowTransferHistory)
    }

    fn zoom_slider(&self, cx: &ViewCx) -> Element<Msg> {
        let (value, range, name) = match self.tab().mode {
            ViewMode::List | ViewMode::Compact => (self.row_px, ROW_HEIGHT_RANGE, tr("Row height")),
            ViewMode::Grid => (self.item_size as f32, ITEM_SIZE_RANGE, tr("Item size")),
        };
        let slider = slider("zoom", name, f64::from(value), f64::from(range.0)..=f64::from(range.1))
            .step(1.0)
            .width(ZOOM_SLIDER_WIDTH)
            .on_change(|v| Msg::SetZoom(v as f32));
        with_tooltip(cx, "zoom", slider, format!("{name} (Ctrl+wheel)"))
    }
}

/// A tab released at `d.x` from its own left edge lands where that point falls in the strip.
fn tab_drop_handler(
    from: usize,
    spans: Vec<(f32, f32)>,
) -> impl Fn(zelazo::app::DragMove) -> Msg + Send + Sync + 'static {
    move |d| {
        let x = spans.get(from).map_or(0.0, |s| s.0) + d.x;
        let to = spans
            .iter()
            .position(|&(start, width)| x < start + width)
            .unwrap_or_else(|| spans.len().saturating_sub(1));
        Msg::MoveTab { from, to }
    }
}

/// The mouse side buttons go back and forward, like in Nautilus, Nemo and cosmic-files (in the pane under the pointer).
fn history_step(button: zelazo::app::PointerButton) -> Msg {
    if button == zelazo::app::PointerButton::Forward {
        Msg::Forward
    } else {
        Msg::Back
    }
}
