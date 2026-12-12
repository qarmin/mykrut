use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::tokens::color;
use zelazo_ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, State, Style, Token};
use zelazo_widgets::{ElementExt, button, checkbox, column, muted, row, separator, text_input, with_tooltip};

use crate::format_util::human_size;
use crate::icons;
use crate::grid_view::{GRID_KEY, cell_height};
use crate::model::{FileManager, Msg};
use crate::nav::Nav;
use crate::tab::ViewMode;

pub const ROW_HEIGHT: f32 = 28.0;
pub const FILES_KEY: &str = "files";
const SIDEBAR_WIDTH: f32 = 200.0;
const TOOL_ICON: u32 = 18;

fn tab_style(selected: bool) -> Style {
    let (fill, border) = if selected {
        (color::SURFACE_VARIANT, Some(Token::new(color::BORDER)))
    } else {
        (color::GHOST, None)
    };
    Style {
        fill: Some(Token::new(fill)),
        border,
        radius: Some(Token::new(zelazo_ir::tokens::radius::SM)),
        foreground: Some(Token::new(if selected { color::ON_SURFACE } else { color::ON_SURFACE_MUTED })),
        ..Style::default()
    }
}

pub fn fixed(width: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size { width: Dimension::Px(width), height: Dimension::Auto },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

pub fn fill<Msg>(element: Element<Msg>) -> Element<Msg> {
    element.map_node(|mut node| {
        node.layout.grow = 1.0;
        node.layout.basis = Dimension::Px(0.0);
        node.layout.min_size = Size { width: Dimension::Px(0.0), height: Dimension::Px(0.0) };
        node
    })
}

impl App for FileManager {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.apply(msg)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.root(cx)
    }
}

impl FileManager {
    fn root(&self, cx: &ViewCx) -> Element<Msg> {
        let typing = cx.focused().is_some_and(|f| f.takes_text);
        let nav = self.nav_geometry(cx);
        let body = Element::container("body")
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                gap: cx.space(Space::Xs),
                align_items: Align::Stretch,
                ..LayoutStyle::default()
            })
            .with_children([self.sidebar(cx), fill(self.files(cx))]);
        let mut root = Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Xs),
                padding: Edges::all(cx.space(Space::Sm)),
                ..LayoutStyle::default()
            })
            .style(Style { fill: Some(Token::new(color::BACKGROUND)), ..Style::default() })
            .with_children([self.tab_strip(cx), self.toolbar(cx), separator("toolbar-rule")])
            .with_children(self.tab().search.is_some().then(|| self.search_bar(cx)))
            .child(fill(body))
            .child(self.status_bar(cx))
            .on_shortcut(move |key, modifiers| {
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
                Some(Msg::Shortcut(key, modifiers, nav))
            });
        if self.menu.is_some() {
            root = root.child(self.context_menu(cx));
        }
        if let Some(dialog) = &self.dialog {
            root = root.child(self.dialog(cx, dialog));
        }
        if let Some(props) = &self.properties {
            root = root.child(Self::properties_dialog(cx, props));
        }
        if let Some(transfer) = &self.transfer {
            root = root.child(Self::transfer_dialog(cx, transfer));
        }
        root
    }

    fn nav_geometry(&self, cx: &ViewCx) -> Nav {
        match self.tab().mode {
            ViewMode::List => {
                let viewport = cx.viewport(FILES_KEY).map_or(400.0, |s| s.height);
                Nav { page: ((viewport / ROW_HEIGHT) as usize).saturating_sub(2).max(1), cols: 1 }
            }
            ViewMode::Grid => {
                let cols = self.grid_columns(cx);
                let viewport = cx.viewport(GRID_KEY).map_or(400.0, |s| s.height);
                let rows = ((viewport / cell_height(self.item_size)) as usize).saturating_sub(1).max(1);
                Nav { page: rows * cols, cols }
            }
        }
    }

    fn files(&self, cx: &ViewCx) -> Element<Msg> {
        match self.tab().mode {
            ViewMode::List => self.list(cx),
            ViewMode::Grid => self.grid(cx),
        }
    }

    fn icon_button(cx: &ViewCx, key: &str, icon: &str, tip: &str, enabled: bool, msg: Msg) -> Element<Msg> {
        let glyph = icons::mono(format!("{key}-icon"), icon, TOOL_ICON);
        let mut node = button(cx, key, tip.to_owned()).ghost().disabled(!enabled).build::<Msg>();
        node = node.map_node(|mut n| {
            n.children.clear();
            n.layout.padding = Edges::all(6.0);
            n
        });
        let node = node.child(glyph);
        let node = if enabled { node.on_press(msg) } else { node };
        with_tooltip(cx, &format!("{key}-tip"), node, tip.to_owned())
    }

    fn tab_strip(&self, cx: &ViewCx) -> Element<Msg> {
        let many = self.tabs.len() > 1;
        let mut items: Vec<Element<Msg>> = Vec::new();
        for (i, tab) in self.tabs.iter().enumerate() {
            let selected = i == self.active;
            let key = format!("tab-{i}");
            let style = tab_style(selected);
            let mut label = Element::new(key.as_str(), Role::Tab)
                .named(tab.title())
                .state(State { selected, ..State::default() })
                .layout(LayoutStyle {
                    direction: FlexDirection::Row,
                    align_items: Align::Center,
                    gap: cx.space(Space::Xs),
                    padding: Edges::symmetric(4.0, cx.space(Space::Md)),
                    ..LayoutStyle::default()
                })
                .style(style)
                .child(icons::colored(format!("{key}-icon"), "folder", 16))
                .child(Element::text(format!("{key}-label"), tab.title()))
                .on_press(Msg::SelectTab(i));
            if many {
                let close = Element::new(format!("{key}-close"), Role::Button)
                    .named("Close tab")
                    .layout(LayoutStyle { padding: Edges::all(2.0), ..LayoutStyle::default() })
                    .child(icons::mono::<Msg>(format!("{key}-close-icon"), "close", 12))
                    .on_press(Msg::CloseTab(i));
                label = label.child(close);
            }
            items.push(label);
        }
        items.push(button(cx, "new-tab", "+").ghost().on_press(Msg::NewTab));
        row(cx, "tab-strip", Space::Xs, items)
    }

    fn toolbar(&self, cx: &ViewCx) -> Element<Msg> {
        let location = if self.tab().editing_path {
            text_input(cx, "path", "Location", self.tab().path_text.clone())
                .build()
                .on_input(Msg::PathEdited)
                .on_submit(|text| Msg::PathSubmit(text.to_owned()))
        } else {
            self.breadcrumbs(cx)
        };
        let hidden = checkbox(cx, "hidden", "Hidden", self.show_hidden).on_toggle(Msg::ShowHidden);
        let has_selection = !self.tab().selected.is_empty();
        row(
            cx,
            "toolbar",
            Space::Xs,
            [
                Self::icon_button(cx, "back", "back", "Back", !self.tab().back.is_empty(), Msg::Back),
                Self::icon_button(cx, "forward", "forward", "Forward", !self.tab().forward.is_empty(), Msg::Forward),
                Self::icon_button(cx, "up", "up", "Up", self.tab().can_go_up(), Msg::Up),
                Self::icon_button(cx, "home", "home", "Home", true, Msg::Home),
                Self::icon_button(cx, "refresh", "refresh", "Refresh", true, Msg::Refresh),
                fill(location),
                Self::icon_button(
                    cx,
                    "view",
                    if self.tab().mode == ViewMode::List { "view-grid-medium" } else { "view-list" },
                    "Toggle grid view",
                    true,
                    Msg::ToggleView,
                ),
                Self::icon_button(cx, "copy", "copy", "Copy", has_selection, Msg::Copy),
                Self::icon_button(cx, "cut", "cut", "Cut", has_selection, Msg::Cut),
                Self::icon_button(cx, "paste", "paste", "Paste", true, Msg::Paste),
                Self::icon_button(cx, "trash", "delete", "Move to trash", has_selection, Msg::TrashSelected),
                hidden,
            ],
        )
    }

    fn breadcrumbs(&self, cx: &ViewCx) -> Element<Msg> {
        let mut crumbs: Vec<Element<Msg>> = Vec::new();
        let mut acc = std::path::PathBuf::new();
        for (i, component) in self.tab().current.components().enumerate() {
            acc.push(component);
            let label = match component {
                std::path::Component::RootDir => "/".to_owned(),
                other => other.as_os_str().to_string_lossy().into_owned(),
            };
            crumbs.push(button(cx, &format!("crumb-{i}"), label).ghost().on_press(Msg::Go(acc.clone())));
        }
        let strip = row(cx, "crumb-strip", Space::Xs, crumbs).map_node(|mut n| {
            n.layout.overflow_x = Overflow::Clip;
            n.layout.grow = 1.0;
            n.layout.basis = Dimension::Px(0.0);
            n
        });
        Element::container("breadcrumbs")
            .layout(LayoutStyle { direction: cx.row_direction(), align_items: Align::Center, ..LayoutStyle::default() })
            .on_pointer_down(|_| Msg::EditPath)
            .child(strip)
    }

    fn sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let items: Vec<_> = self
            .places
            .iter()
            .enumerate()
            .map(|(i, place)| {
                let key = format!("place-{i}");
                let active = place.path == self.tab().current;
                let mut b = button(cx, &key, place.name.clone());
                b = if active { b.secondary() } else { b.ghost() };
                let b = b.build::<Msg>().map_node(|mut n| {
                    n.children.clear();
                    n.layout.justify = zelazo_ir::Justify::Start;
                    n.layout.direction = FlexDirection::Row;
                    n.layout.gap = 8.0;
                    n
                });
                let name = Element::text(format!("{key}-name"), place.name.clone());
                b.child(icons::colored(format!("{key}-icon"), place.icon, 18)).child(name).on_press(Msg::Go(place.path.clone()))
            })
            .collect();
        column(cx, "places", Space::Xs, items).map_node(|mut node| {
            node.layout.size = fixed(SIDEBAR_WIDTH).size;
            node.layout.shrink = 0.0;
            node.layout.overflow_y = Overflow::Scroll;
            node
        })
    }

    fn status_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let free = self
            .tab()
            .free_space
            .map_or_else(String::new, |d| format!("{} free of {}", human_size(d.free), human_size(d.total)));
        let free = muted("status-free", free);
        row(cx, "status-bar", Space::Md, [fill(muted("status", self.status())), free])
    }
}
