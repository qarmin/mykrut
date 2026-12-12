use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::tokens::color;
use zelazo_ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, State, Style, Token};
use zelazo_widgets::{
    ElementExt, MenuItem, button, checkbox, column, context_menu, dialog, muted, row, separator, text_input,
    virtual_list,
};

use crate::format_util::{human_mtime, human_size};
use crate::listing::SortKey;
use crate::model::{Dialog, FileManager, Msg};

pub const ROW_HEIGHT: f32 = 28.0;
const SIDEBAR_WIDTH: f32 = 200.0;
const SIZE_WIDTH: f32 = 90.0;
const MODIFIED_WIDTH: f32 = 150.0;
const KIND_WIDTH: f32 = 140.0;

fn fixed(width: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size { width: Dimension::Px(width), height: Dimension::Auto },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn fill<Msg>(element: Element<Msg>) -> Element<Msg> {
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
        let body = Element::container("body")
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                gap: cx.space(Space::Xs),
                align_items: Align::Stretch,
                ..LayoutStyle::default()
            })
            .with_children([self.sidebar(cx), fill(self.list(cx))]);
        let mut root = Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Xs),
                padding: Edges::all(cx.space(Space::Sm)),
                ..LayoutStyle::default()
            })
            .style(Style { fill: Some(Token::new(color::BACKGROUND)), ..Style::default() })
            .child(self.toolbar(cx))
            .child(separator("toolbar-rule"))
            .child(fill(body))
            .child(muted("status", self.status()))
            .on_shortcut(move |key, modifiers| {
                let editing_key = matches!(key, Key::Delete | Key::Backspace | Key::Enter | Key::Char(_));
                (!(typing && editing_key && !modifiers.ctrl)).then_some(Msg::Shortcut(key, modifiers))
            });
        if self.menu.is_some() {
            root = root.child(self.context_menu(cx));
        }
        if let Some(dialog) = &self.dialog {
            root = root.child(self.dialog(cx, dialog));
        }
        root
    }

    fn toolbar(&self, cx: &ViewCx) -> Element<Msg> {
        let nav = |key: &'static str, label: &str, enabled: bool, msg: Msg| {
            button(cx, key, label).ghost().disabled(!enabled).on_press(msg)
        };
        let path = fill(
            text_input(cx, "path", "Location", self.path_text.clone())
                .build()
                .on_input(Msg::PathEdited)
                .on_submit(|text| Msg::PathSubmit(text.to_owned())),
        );
        let hidden = checkbox(cx, "hidden", "Hidden", self.show_hidden).on_toggle(Msg::ShowHidden);
        row(
            cx,
            "toolbar",
            Space::Xs,
            [
                nav("back", "Back", !self.back.is_empty(), Msg::Back),
                nav("forward", "Forward", !self.forward.is_empty(), Msg::Forward),
                nav("up", "Up", self.can_go_up(), Msg::Up),
                nav("home", "Home", true, Msg::Home),
                nav("refresh", "Refresh", true, Msg::Refresh),
                path,
                hidden,
            ],
        )
    }

    fn sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let items = self.places.iter().enumerate().map(|(i, place)| {
            let key = format!("place-{i}");
            let active = place.path == self.current;
            let b = button(cx, &key, place.name.clone());
            let b = if active { b.secondary() } else { b.ghost() };
            b.on_press(Msg::Go(place.path.clone()))
        });
        let items: Vec<_> = items.collect();
        let mut column = column(cx, "places", Space::Xs, items);
        column = column.map_node(|mut node| {
            node.layout.size = fixed(SIDEBAR_WIDTH).size;
            node.layout.shrink = 0.0;
            node.layout.overflow_y = Overflow::Scroll;
            node
        });
        column
    }

    fn header_cell(&self, cx: &ViewCx, key: SortKey, layout: LayoutStyle) -> Element<Msg> {
        let arrow = match (self.sort_key == key, self.descending) {
            (true, true) => " v",
            (true, false) => " ^",
            _ => "",
        };
        let id = format!("sort-{}", key.index());
        let label = format!("{}{arrow}", key.label());
        button(cx, &id, label).ghost().on_press(Msg::SortBy(key)).map_node(|mut node| {
            node.layout.size = layout.size;
            node.layout.grow = layout.grow;
            node.layout.shrink = layout.shrink;
            node
        })
    }

    fn list(&self, cx: &ViewCx) -> Element<Msg> {
        let name_layout = LayoutStyle { grow: 1.0, ..LayoutStyle::default() };
        let header = row(
            cx,
            "list-header",
            Space::Xs,
            [
                self.header_cell(cx, SortKey::Name, name_layout),
                self.header_cell(cx, SortKey::Size, fixed(SIZE_WIDTH)),
                self.header_cell(cx, SortKey::Modified, fixed(MODIFIED_WIDTH)),
                self.header_cell(cx, SortKey::Kind, fixed(KIND_WIDTH)),
            ],
        );
        let rows = virtual_list(cx, "files", "Files", self.entries.len(), ROW_HEIGHT).build(|i| self.file_row(cx, i));
        let background = Element::container("files-pane")
            .layout(LayoutStyle { direction: FlexDirection::Column, ..LayoutStyle::default() })
            .on_context_menu(|p| Msg::OpenMenu(p.x, p.y, None))
            .on_pointer_down(|_| Msg::BackgroundDown)
            .child(header)
            .child(fill(rows));
        background
    }

    fn file_row(&self, cx: &ViewCx, index: usize) -> Element<Msg> {
        let Some(entry) = self.entries.get(index) else {
            return Element::container(format!("row-empty-{index}"));
        };
        let selected = self.selected.contains(&entry.path);
        let name = if entry.is_dir() { format!("{}/", entry.name()) } else { entry.name().to_owned() };
        let size = if entry.is_dir() { String::new() } else { human_size(entry.size) };
        let kind = entry.mime.clone().unwrap_or_default();
        let cell = |key: &str, text: String, layout: LayoutStyle| {
            Element::text(format!("row-{index}-{key}"), text)
                .layout(LayoutStyle { align_items: Align::Center, ..layout })
        };
        Element::new(format!("row-{index}"), Role::ListItem)
            .named(entry.name().to_owned())
            .state(State { selected, ..State::default() })
            .layout(LayoutStyle {
                direction: cx.row_direction(),
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
                size: Size { width: Dimension::Percent(100.0), height: Dimension::Px(ROW_HEIGHT) },
                ..LayoutStyle::default()
            })
            .on_pointer_down(move |p| Msg::RowDown { row: index, modifiers: p.modifiers, clicks: p.clicks })
            .on_context_menu(move |p| Msg::OpenMenu(p.x, p.y, Some(index)))
            .child(cell("name", name, LayoutStyle { grow: 1.0, ..LayoutStyle::default() }))
            .child(cell("size", size, fixed(SIZE_WIDTH)))
            .child(cell("modified", human_mtime(entry.mtime), fixed(MODIFIED_WIDTH)))
            .child(cell("kind", kind, fixed(KIND_WIDTH)))
    }

    fn context_menu(&self, cx: &ViewCx) -> Element<Msg> {
        let Some(menu) = &self.menu else { return Element::container("no-menu") };
        let items: Vec<MenuItem> = if menu.on_row {
            let single = self.selected.len() == 1;
            vec![
                MenuItem::new("Open"),
                MenuItem::new("Rename").disabled(!single).shortcut("F2"),
                MenuItem::new("Move to trash").shortcut("Del"),
                MenuItem::new("New folder").divided(),
                MenuItem::new("Refresh"),
            ]
        } else {
            vec![MenuItem::new("New folder"), MenuItem::new("Refresh")]
        };
        context_menu(cx, "context-menu", menu.at, items, Msg::MenuPick, Msg::CloseMenu)
    }

    fn dialog(&self, cx: &ViewCx, dialog_kind: &Dialog) -> Element<Msg> {
        let title = match dialog_kind {
            Dialog::NewFolder => "New folder",
            Dialog::Rename(_) => "Rename",
        };
        let field = text_input(cx, "dialog-name", "Name", self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel").ghost().on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", "OK").primary().on_press(Msg::DialogOk),
            ],
        );
        dialog(cx, "dialog", title, [field, buttons])
    }
}
