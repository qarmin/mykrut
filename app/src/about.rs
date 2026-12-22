//! The Help menu's About dialog (Nautilus, Nemo and cosmic-files have one): name, version, what it is, license.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Style, TextAlign, Token, tokens::color},
    widgets::{button, column, dialog, muted, row, title},
};

use crate::{
    i18n::{tr, trf},
    icons,
    model::{FileManager, Msg},
};

const ART: u32 = 64;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LICENSE: &str = env!("CARGO_PKG_LICENSE");
/// The folder icon stands in for an application icon, which mykrut does not have yet.
const ART_ICON: &str = "folder";

impl FileManager {
    pub(crate) fn about_view(cx: &ViewCx) -> Element<Msg> {
        let facts = column(
            cx,
            "about-facts",
            Space::Sm,
            [
                icons::colored("about-icon", ART_ICON, ART),
                title("about-name", "mykrut"),
                muted("about-version", trf("Version {version}", &[("version", VERSION)])),
                Element::text("about-summary", tr("A file manager for Linux, written in Rust")),
                muted("about-license", trf("License: {license}", &[("license", LICENSE)])),
                Element::text(
                    "about-built",
                    tr("Built on the zelazo user interface toolkit and the imagia image library"),
                )
                .style(Style {
                    foreground: Some(Token::new(color::ON_SURFACE_MUTED)),
                    ..Style::default().text_align(TextAlign::Center)
                }),
            ],
        )
        .map_node(|mut n| {
            n.layout.align_items = Align::Center;
            n
        });
        let buttons = row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [button(cx, "dialog-cancel", tr("Close"))
                .primary()
                .on_press(Msg::DialogCancel)],
        );
        crate::dialogs::dismissable(
            dialog(cx, "dialog", tr("About mykrut"), vec![facts, buttons]),
            Msg::DialogCancel,
        )
    }
}
