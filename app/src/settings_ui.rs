use mykrut_core::ThumbSize;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    theme::Theme,
    widgets::{button, checkbox, dialog, label, muted, radio_group, row, slider},
};

use crate::{
    dialogs::dismissable,
    icons::IconStyle,
    model::{FileManager, Msg},
};

const THUMB_SIZES: [ThumbSize; 4] = [
    ThumbSize::Normal,
    ThumbSize::Large,
    ThumbSize::XLarge,
    ThumbSize::XxLarge,
];

pub fn thumb_size_from_index(index: u8) -> ThumbSize {
    THUMB_SIZES
        .get(usize::from(index))
        .copied()
        .unwrap_or(ThumbSize::XLarge)
}

/// Name of the text token (`type.list`) the file list is drawn in; only it follows the zoom of the list.
pub const LIST_TYPE: &str = "type.list";
const LIST_TYPE_KEY: &str = "list";

/// The built-in theme plus the list text token: the body text scaled by `list_scale`, everything else unchanged.
pub fn theme_for(dark: bool, list_scale: f32) -> Theme {
    let mut theme = if dark { Theme::dark() } else { Theme::light() };
    if let Some(body) = theme.typography.get("body").cloned() {
        let mut list = body;
        list.size = (list.size * list_scale).round();
        list.line_height = (list.line_height * list_scale).round();
        theme.typography.insert(LIST_TYPE_KEY.to_owned(), list);
    }
    theme
}

#[cfg(test)]
pub fn both_themes() -> Vec<Theme> {
    vec![theme_for(true, 1.0), theme_for(false, 1.0)]
}

impl FileManager {
    pub(crate) fn apply_settings(&mut self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::OpenSettings => self.settings_open = true,
            Msg::CloseSettings => self.settings_open = false,
            Msg::SetDarkTheme(dark) => {
                self.dark_theme = *dark;
                self.persist();
                return Task::set_theme(theme_for(*dark, self.text_scale()));
            }
            Msg::SetThumbSize(index) => {
                self.thumb_size_index = *index;
                self.thumbs.size = thumb_size_from_index(*index);
                self.thumbs.clear();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::ResizeColumn(index, width) => {
                if let Some(slot) = self.col_widths.get_mut(*index) {
                    *slot = width.clamp(crate::model::MIN_COLUMN, crate::model::MAX_COLUMN);
                    self.persist();
                }
            }
            Msg::SetMenuBar(show) => {
                self.show_menu_bar = *show;
                self.menu_bar_state = zelazo::widgets::MenuBarState::default();
                self.persist();
            }
            Msg::SetIconStyle(style) => {
                self.icon_style = *style;
                crate::icons::set_style(*style);
                self.persist();
            }
            Msg::SetColumn(index, visible) => {
                if let Some(slot) = self.columns.get_mut(*index) {
                    *slot = *visible;
                    self.persist();
                }
            }
            Msg::SetItemSize(px) => {
                self.set_item_size(*px);
                self.persist();
            }
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn settings_dialog(&self, cx: &ViewCx) -> Element<Msg> {
        let theme = radio_group(
            cx,
            "set-theme",
            "Theme",
            ["Dark", "Light"],
            Some(usize::from(!self.dark_theme)),
        )
        .horizontal()
        .on_select(|i| Msg::SetDarkTheme(i == 0));
        let thumbs = radio_group(
            cx,
            "set-thumbs",
            "Thumbnail size",
            ["128", "256", "512", "1024"],
            Some(usize::from(self.thumb_size_index)),
        )
        .horizontal()
        .on_select(|i| Msg::SetThumbSize(i as u8));
        let icons = radio_group(
            cx,
            "set-icons",
            "File icons",
            IconStyle::ALL.map(IconStyle::label),
            IconStyle::ALL.iter().position(|s| *s == self.icon_style),
        )
        .horizontal()
        .on_select(|i| Msg::SetIconStyle(IconStyle::ALL.get(i).copied().unwrap_or_default()));
        let item = slider("set-item", "Item size", f64::from(self.item_size), 64.0..=256.0)
            .step(16.0)
            .on_change(|v| Msg::SetItemSize(v as u32));
        let hidden = checkbox(cx, "set-hidden", "Show hidden files", self.show_hidden).on_toggle(Msg::ShowHidden);
        let column = |i: usize, key: &str, name: &str| {
            checkbox(cx, key, name, self.columns.get(i).copied().unwrap_or(true))
                .on_toggle(move |v| Msg::SetColumn(i, v))
        };
        let columns = row(
            cx,
            "set-columns",
            Space::Md,
            [
                column(0, "set-col-size", "Size"),
                column(1, "set-col-modified", "Modified"),
                column(2, "set-col-kind", "Type"),
            ],
        );
        let body = [
            label("set-theme-title", "Theme"),
            theme,
            label("set-thumb-title", "Thumbnail size (px)"),
            thumbs,
            label("set-item-title", "Grid item size"),
            item,
            label("set-behavior-title", "Behavior"),
            hidden,
            checkbox(
                cx,
                "set-folders-first",
                "Sort folders before files",
                self.behavior.folders_first,
            )
            .on_toggle(Msg::SetFoldersFirst),
            checkbox(
                cx,
                "set-single-click",
                "Open items with a single click",
                self.behavior.single_click,
            )
            .on_toggle(Msg::SetSingleClick),
            checkbox(cx, "set-menu-bar", "Show the menu bar", self.show_menu_bar).on_toggle(Msg::SetMenuBar),
            label("set-icons-title", "File icons"),
            icons,
            checkbox(
                cx,
                "set-auto-refresh",
                "Refresh automatically when files change (experimental)",
                self.auto_refresh,
            )
            .on_toggle(Msg::SetAutoRefresh),
            label("set-col-title", "List columns"),
            columns,
            muted("set-note", "Thumbnails are cached in ~/.cache/thumbnails"),
            row(
                cx,
                "set-buttons",
                Space::Sm,
                [button(cx, "set-close", "Close").primary().on_press(Msg::CloseSettings)],
            ),
        ];
        dismissable(dialog(cx, "settings-dialog", "Settings", body), Msg::CloseSettings)
    }
}
