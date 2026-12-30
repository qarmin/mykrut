//! Dialogs that stay inside a window of any size.

use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{Dimension, Edges, FlexDirection, LayoutStyle, Node, NodeKey, Overflow, Size},
};

use crate::model::Msg;

/// Between a dialog as high as the window and the edges of the window.
pub const WINDOW_MARGIN: f32 = 8.0;

/// `backdrop` (a zelazo dialog, which scrolls what is between its title and its buttons in a low window) kept off the
/// edges of the window. What gets lower by itself ([`page_scrolls`]) is taken out of the scrolling box of zelazo, so
/// that the tabs of a dialog stay in sight and only their page scrolls.
pub fn fitted(backdrop: Element<Msg>) -> Element<Msg> {
    backdrop.map_node(|mut backdrop| {
        backdrop.layout.padding = Edges::all(WINDOW_MARGIN);
        for card in &mut backdrop.children {
            let scrolled = NodeKey::joined(card.key.as_str(), "-body");
            for part in &mut card.children {
                if part.key == scrolled && matches!(part.children.as_slice(), [only] if gives_way(only)) {
                    let Some(mut only) = part.children.pop() else { continue };
                    give_way(&mut only);
                    *part = only;
                }
            }
        }
        backdrop
    })
}

/// Lets `node` get lower than its content when the window is too low for it.
fn give_way(node: &mut Node) {
    node.layout.shrink = 1.0;
    node.layout.min_size.height = Dimension::Px(0.0);
}

fn gives_way(node: &Node) -> bool {
    node.layout.min_size.height == Dimension::Px(0.0)
}

/// The page of a dialog of tabs, to be given to zelazo's `tabs` and then [`page_scrolls`]: as high on every tab, so
/// the dialog does not jump when another one is chosen, and scrolled when it holds more or the window is low.
pub fn page(cx: &ViewCx, key: &str, height: f32, content: Vec<Element<Msg>>) -> Element<Msg> {
    let edge = cx.space(Space::Lg);
    Element::container(key)
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            gap: cx.space(Space::Md),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(height),
            },
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(0.0),
            },
            shrink: 1.0,
            overflow_y: Overflow::Scroll,
            margin: Edges {
                right: -edge,
                ..Edges::default()
            },
            padding: Edges {
                right: edge,
                ..Edges::default()
            },
            ..LayoutStyle::default()
        })
        .with_children(content.into_iter().map(|part| {
            part.map_node(|mut node| {
                node.layout.shrink = 0.0;
                node
            })
        }))
}

/// `tabs` whose panel holds a [`page`]: the page gets lower with the window and the tabs stay.
pub fn page_scrolls(tabs: Element<Msg>) -> Element<Msg> {
    tabs.map_node(|mut node| {
        give_way(&mut node);
        if let Some((panel, strip)) = node.children.split_last_mut() {
            give_way(panel);
            for tab_row in strip {
                tab_row.layout.shrink = 0.0;
            }
        }
        node
    })
}

/// A [`fitted`] dialog that Escape anywhere inside it closes by sending `msg`.
pub fn dismissable(backdrop: Element<Msg>, msg: Msg) -> Element<Msg> {
    fitted(backdrop).on_key(move |key, _| (key == Key::Escape).then(|| msg.clone()))
}
