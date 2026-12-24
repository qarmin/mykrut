//! The bottom line of the window: free disk space at the left, what is shown or selected in the middle, at the right
//! the buttons that come and go and the zoom strokes.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Dimension, Justify, Room},
    widgets::{button, muted, row},
};

use crate::{
    format_util::human_size,
    model::{FileManager, Msg},
    undo::UNDO_OFFER_BUTTON,
};

/// What the line is high inside its paddings, whatever comes and goes in it.
pub(crate) const HEIGHT: f32 = 22.0;
/// From this width of the window on everything has room in every language, so nothing is measured.
const ROOMY_PX: f32 = 1000.0;
/// What the status text keeps in a narrow window before other parts give way to it.
const LEAST_STATUS_PX: f32 = 100.0;
/// What gives way in a narrow window, first to last; the undo offer and the transfers are in the menus too.
const GIVE_WAY: [&str; 3] = [FREE, HISTORY_BUTTON, UNDO_OFFER_BUTTON];
const FREE: &str = "status-free";
const HISTORY_BUTTON: &str = "status-history";
/// What the widths of the parts of an end can gain together when each is rounded to pixels.
const ROUNDING: f32 = 2.0;
const NO_BREAK_SPACE: &str = "\u{a0}";

/// An end of the status bar: both take the same share of what the middle leaves, so the middle stays centered.
fn end(element: Element<Msg>, justify: Justify) -> Element<Msg> {
    element.map_node(|mut node| {
        node.layout.grow = 1.0;
        node.layout.basis = Dimension::Px(0.0);
        node.layout.justify = justify;
        node.layout.padding.left = ROUNDING;
        node.layout.padding.right = ROUNDING;
        node
    })
}

/// A button of the status bar: as low as its text allows, so the bar keeps its height when one appears, and as wide as
/// its text, which would else wrap in a narrow window.
pub(crate) fn status_button(cx: &ViewCx, key: &str, label: String, pressed: Msg) -> Element<Msg> {
    let button = button(cx, key, label).ghost().on_press(pressed);
    let width = cx.measure(&button, Room::Unlimited).map(|size| size.width.ceil());
    button.map_node(|mut node| {
        if let Some(width) = width {
            node.layout.min_size.width = Dimension::Px(width);
        }
        node.layout.size.height = Dimension::Px(HEIGHT);
        node.layout.min_size.height = Dimension::Px(HEIGHT);
        node.layout.padding.top = 0.0;
        node.layout.padding.bottom = 0.0;
        node
    })
}

impl FileManager {
    pub(crate) fn status_bar(&self, cx: &ViewCx) -> Element<Msg> {
        let free = self.tab().free_space.map_or_else(String::new, |d| {
            crate::i18n::trf(
                "{free} free of {total}",
                &[("free", &human_size(d.free)), ("total", &human_size(d.total))],
            )
        });
        let status = Element::text("status", self.status()).ellipsis().map_node(|mut node| {
            node.layout.min_size.width = Dimension::Px(0.0);
            node
        });
        // without breaks the text keeps its whole width when a long status takes the rest of the line
        let free = free.replace(' ', NO_BREAK_SPACE);
        let ends = |given_way: usize| {
            let shown = |key: &'static str, part: Element<Msg>| {
                let gone = GIVE_WAY.iter().take(given_way).any(|gone| *gone == key);
                if gone { Element::container(key) } else { part }
            };
            let left = row(cx, "status-left", Space::Md, [shown(FREE, muted(FREE, free.as_str()))]);
            let buttons = self.stop_connecting_button(cx).into_iter().chain([
                self.cancel_delete_button(cx),
                shown(UNDO_OFFER_BUTTON, self.undo_offer_button(cx)),
                shown(HISTORY_BUTTON, self.history_button(cx)),
                self.zoom_strip(cx),
            ]);
            (left, row(cx, "status-right", Space::Md, buttons))
        };
        let window = cx.window_size().0;
        let width = |part: &Element<Msg>| cx.measure(part, Room::Unlimited).map_or(0.0, |size| size.width);
        let fits = |(left, right): &(Element<Msg>, Element<Msg>)| {
            // nothing is known of the window before its first layout
            window <= 0.0 || window >= ROOMY_PX || width(left) + width(right) + LEAST_STATUS_PX <= window
        };
        let (left, right) = (0..GIVE_WAY.len())
            .map(ends)
            .find(fits)
            .unwrap_or_else(|| ends(GIVE_WAY.len()));
        row(
            cx,
            "status-bar",
            Space::Md,
            [end(left, Justify::Start), status, end(right, Justify::End)],
        )
        .map_node(|mut node| {
            node.layout.size.height = Dimension::Px(HEIGHT);
            node
        })
    }

    /// Opens the finished transfers; an empty slot until the first one finished.
    fn history_button(&self, cx: &ViewCx) -> Element<Msg> {
        if self.transfer_history.is_empty() {
            return Element::container(HISTORY_BUTTON);
        }
        let count = self.transfer_history.len().to_string();
        let label = crate::i18n::trf("Transfers ({count})", &[("count", &count)]);
        status_button(cx, HISTORY_BUTTON, label, Msg::ShowTransferHistory)
    }
}
