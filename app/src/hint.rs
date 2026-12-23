//! Tooltips of the window itself, kept away while something lies over it.

use zelazo::{
    app::{Element, ViewCx},
    ir::{FlexDirection, LayoutStyle, NodeKey},
    widgets::with_tooltip,
};

use crate::model::{FileManager, Msg};

impl FileManager {
    /// A menu or a dialog lies over the window. The pointer resting under it still counts as hovering there, and a
    /// tooltip is drawn above everything.
    fn is_covered(&self) -> bool {
        self.menu.is_some()
            || self.menu_bar_state.open.is_some()
            || (self.dialog.is_some() && self.rename_anchor().is_none())
            || self.conflicting().is_some()
            || self.properties.is_some()
            || self.settings_open
            || self.open_with.is_some()
            || self.folder_pick.is_some()
            || self.preview.is_some()
    }

    pub(crate) fn hint(&self, cx: &ViewCx, key: &str, element: Element<Msg>, text: impl Into<String>) -> Element<Msg> {
        if self.is_covered() {
            without_tooltip(key, element, text.into())
        } else {
            with_tooltip(cx, key, element, text)
        }
    }
}

/// What `with_tooltip` makes of an element that is not hovered: the same nodes, so nothing moves when a dialog opens.
fn without_tooltip(key: &str, element: Element<Msg>, text: String) -> Element<Msg> {
    let described = element.map_node(|mut node| {
        node.description = Some(Box::new(text.into()));
        node
    });
    Element::container(NodeKey::joined(key, "-tooltip-anchor"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        })
        .child(described)
}
