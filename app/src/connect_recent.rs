//! The servers connected before, listed in the "Connect to server" dialog like Nautilus' recent servers: a click
//! puts the address in the field, a double click connects.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, LayoutStyle, Role, Size, State, Style, Token, tokens::color},
    widgets::{column, muted},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    servers::ServerEntry,
};

/// More would push the dialog's buttons off a small window; the sidebar lists them all.
const MAX_SHOWN: usize = 6;
const ROW_HEIGHT: f32 = 48.0;
const ICON: u32 = 20;
pub const TITLE_KEY: &str = "connect-recent-title";

fn row_key(index: usize) -> String {
    format!("connect-recent-{index}")
}

fn server_row(cx: &ViewCx, index: usize, server: &ServerEntry, chosen: bool) -> Element<Msg> {
    let key = row_key(index);
    let uri = server.uri.clone();
    let fill = if chosen { color::SELECTION } else { color::SURFACE };
    let texts = crate::view::fill(column(
        cx,
        &format!("{key}-texts"),
        Space::Xs,
        [
            Element::text(format!("{key}-name"), server.name.clone()).ellipsis(),
            muted(&format!("{key}-uri"), server.uri.clone()).ellipsis(),
        ],
    ));
    Element::new(key.clone(), Role::ListItem)
        .named(server.name.clone())
        .state(State {
            selected: chosen,
            ..State::default()
        })
        .layout(LayoutStyle {
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            padding: Edges::symmetric(0.0, 8.0),
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(ROW_HEIGHT),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(fill)),
            ..Style::default()
        })
        .child(crate::icons::themed(
            format!("{key}-icon"),
            crate::servers::scheme_icon(&server.uri),
            ICON,
        ))
        .child(texts)
        .on_pointer_down(move |p| {
            if p.clicks >= 2 {
                Msg::ConnectRecent(uri.clone())
            } else {
                Msg::DialogInput(uri.clone())
            }
        })
}

impl FileManager {
    /// The heading and rows of the remembered servers, the newest first; nothing when none is remembered.
    pub(crate) fn connect_recent(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let entries = &self.servers.entries;
        if entries.is_empty() {
            return Vec::new();
        }
        let typed = crate::servers::without_password(&self.dialog_text);
        let rows = entries
            .iter()
            .rev()
            .take(MAX_SHOWN)
            .enumerate()
            .map(|(i, server)| server_row(cx, i, server, server.uri == typed));
        let list = column(cx, "connect-recent", Space::Xs, rows);
        vec![muted(TITLE_KEY, tr("Recent servers")), list]
    }

    pub(crate) fn connect_recent_picked(&mut self, uri: String) -> zelazo::app::Task<Msg> {
        self.dialog_text = uri;
        self.confirm_dialog()
    }
}
