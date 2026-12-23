//! Dialogs that stay inside a window of any size.

use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{Dimension, Edges, FlexDirection, LayoutStyle, Node, NodeKey, Overflow, Size},
};

use crate::model::Msg;

/// Between a dialog as high as the window and the edges of the window.
const WINDOW_MARGIN: f32 = 8.0;

/// `backdrop` (a zelazo dialog) with the card kept inside the window: in a low one what is between its title and its
/// buttons scrolls, so the buttons are always in reach.
pub fn fitted(backdrop: Element<Msg>) -> Element<Msg> {
    backdrop.map_node(|mut backdrop| {
        backdrop.layout.padding = Edges::all(WINDOW_MARGIN);
        for card in &mut backdrop.children {
            card.layout.max_size = Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            };
            let mut parts = std::mem::take(&mut card.children).into_iter();
            let (title, buttons) = (parts.next(), parts.next_back());
            let mut middle: Vec<Node> = parts.collect();
            if !matches!(middle.as_slice(), [only] if gives_way(only)) {
                let mut content = Node::container(NodeKey::joined(card.key.as_str(), "-content"));
                content.layout = LayoutStyle {
                    direction: FlexDirection::Column,
                    gap: card.layout.gap,
                    overflow_y: Overflow::Scroll,
                    // the scroll bar stands in the padding of the card, not on the content
                    margin: Edges {
                        right: -card.layout.padding.right,
                        ..Edges::default()
                    },
                    padding: Edges {
                        right: card.layout.padding.right,
                        ..Edges::default()
                    },
                    ..LayoutStyle::default()
                };
                give_way(&mut content);
                content.children = std::mem::take(&mut middle);
                for part in &mut content.children {
                    part.layout.shrink = 0.0;
                }
                middle.push(content);
            }
            let whole = |mut part: Node| {
                part.layout.shrink = 0.0;
                part
            };
            let (title, buttons) = (title.map(whole), buttons.map(whole));
            card.children = title.into_iter().chain(middle).chain(buttons).collect();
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
    node.layout.shrink > 0.0 && node.layout.min_size.height == Dimension::Px(0.0)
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
