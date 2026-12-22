//! The Help menu's About dialog (Nautilus, Nemo and cosmic-files have one): name, version, what it is, license.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Style, TextAlign, Token, tokens::color},
    shell::WindowIcon,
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
const ART_ICON: &str = "mykrut";

/// Side of the window icon in pixels; desktops scale it for the title bar and the taskbar.
const WINDOW_ICON_PX: u32 = 64;

/// The application icon for the window (X11 and desktops that read it; Wayland takes it from the desktop file).
pub fn window_icon() -> Option<WindowIcon> {
    let mut rgba = Vec::new();
    let info = imagia::Decode::new(crate::icon_files::APP_ICON)
        .render_size(WINDOW_ICON_PX, WINDOW_ICON_PX)
        .run_rgba_into(&mut rgba)
        .inspect_err(|e| tracing::warn!("window icon: {e}"))
        .ok()?;
    WindowIcon::new(rgba, info.width, info.height)
}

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

#[cfg(test)]
mod tests {
    #[test]
    fn the_application_icon_renders_for_the_window() {
        assert!(super::window_icon().is_some());
    }
}
