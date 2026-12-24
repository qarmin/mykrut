//! The folder tree and the switch of the sidebar's modes as they are drawn.

use std::path::Path;

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Edges, LayoutStyle, Node, Role, Token, tokens::radius},
    widgets::{row, tree_view},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    side_tree::{MODES_KEY, SidebarMode, TREE_KEY, TREE_ROW, TreeMsg},
};

/// Width a row keeps for the disclosure mark and the start of its label when the indent shrinks.
const MARK_AND_LABEL: f32 = 76.0;
const MIN_INDENT: f32 = 2.0;
const TREE_ICON: u32 = crate::places::PLACE_ICON;
const FOLDER_ICON: &str = "folder";
/// Height of the tree before the first frame measured the sidebar: enough rows for a tall window.
const FALLBACK_HEIGHT: f32 = 1200.0;

/// `tree` without its frame, its rows clear on the sidebar like the places; the current folder keeps its fill.
fn on_the_sidebar(tree: Element<Msg>) -> Element<Msg> {
    fn clear_rows(node: &mut Node) {
        if node.role == Role::TreeItem {
            node.style.fill = Some(crate::palette::sidebar_entry_fill(node.state.selected));
            node.style.radius = Some(Token::new(radius::SM));
        } else {
            node.children.iter_mut().for_each(clear_rows);
        }
    }
    tree.map_node(|mut node| {
        node.style.fill = None;
        node.style.border = None;
        node.children.iter_mut().for_each(clear_rows);
        node
    })
}

impl FileManager {
    pub(crate) fn sidebar_modes(&self, cx: &ViewCx) -> Element<Msg> {
        let buttons = SidebarMode::ALL.iter().enumerate().map(|(i, &mode)| {
            self.toggle_button(
                cx,
                &format!("{MODES_KEY}-{i}"),
                mode.icon(),
                mode.label(),
                self.side_tree.mode == mode,
                Msg::Tree(TreeMsg::Mode(mode)),
            )
        });
        let padding = Edges::symmetric(cx.space(Space::Xs), cx.space(Space::Sm));
        crate::palette::surface(row(cx, MODES_KEY, Space::Xs, buttons), crate::palette::SIDEBAR, padding)
    }

    /// A place's own icon (home, documents, ...) for its folder, the plain folder for the others.
    pub(crate) fn place_icon(&self, path: &Path) -> &'static str {
        self.places
            .iter()
            .find(|place| place.path == path)
            .map_or(FOLDER_ICON, |place| place.icon)
    }

    /// The tree filling the sidebar above the mode switch.
    pub(crate) fn tree_sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let tree = &self.side_tree;
        let gap = cx.space(Space::Xs);
        let height = match (cx.size(crate::view::BODY_KEY), cx.size(MODES_KEY)) {
            (Some(all), Some(modes)) => (all.height - modes.height - gap).max(TREE_ROW),
            _ => FALLBACK_HEIGHT,
        };
        let deepest = tree.rows().iter().map(|row| row.depth).max().unwrap_or(0).max(1) as f32;
        // zelazo keeps a row at least as wide as its indent, so deep rows would stick out of a narrow sidebar.
        let room = (self.sidebar_px - MARK_AND_LABEL).max(0.0) / deepest;
        let indent = cx.controls().tree_indent.min(room).max(MIN_INDENT);
        let view = tree_view(cx, TREE_KEY, tr("Folders"), tree.rows(), height)
            .row_height(TREE_ROW)
            .indent(indent)
            .selected(tree.selected_row())
            .reveal_selected(tree.reveal())
            .build_icons(
                |index, _| {
                    let folder = tree.path_of(index).unwrap_or(Path::new(""));
                    let key = format!("{TREE_KEY}-icon-{index}");
                    let icon = match tree.device_icon(folder) {
                        Some(icon) => crate::icons::themed(key, icon.name(), TREE_ICON),
                        None => self.folder_icon(key, folder, TREE_ICON),
                    };
                    // the tree puts no gap between the icon and the label
                    Some(
                        Element::container(format!("{TREE_KEY}-iconbox-{index}"))
                            .layout(LayoutStyle {
                                padding: Edges {
                                    right: cx.space(Space::Xs),
                                    ..Edges::all(0.0)
                                },
                                ..LayoutStyle::default()
                            })
                            .child(icon),
                    )
                },
                |input| Msg::Tree(TreeMsg::Input(input)),
            );
        // Filling the column keeps the frame right before the sidebar's height was measured; `height` then only
        // decides how many rows are built.
        self.tree_with_targets(cx, on_the_sidebar(view))
    }
}
