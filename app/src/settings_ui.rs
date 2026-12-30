use mykrut_core::ThumbSize;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Style, Token, tokens::typography},
    theme::Theme,
    widgets::{
        DropdownState, button, checkbox, dialog_with_width, dropdown, label, muted, radio_group, row, slider, tabs,
    },
};

use crate::{
    behavior::Typing,
    columns::Column,
    date_format::DateFormat,
    dialog_fit::dismissable,
    dir_counts::Reach,
    grid_caption::GridCaption,
    i18n::{LanguageChoice, tr},
    icons::IconStyle,
    look::Look,
    model::{FileManager, Msg},
    script_prompt::ScriptAction,
    tab::ViewMode,
    theme_mode::ThemeMode,
    thumb_limit::ThumbLimit,
};

/// The title of a group of settings, in the strong type so the options under it read as its children.
fn section_title(key: &str, text: &str) -> Element<Msg> {
    label(key, text.to_owned()).style(Style {
        typography: Some(Token::new(typography::STRONG)),
        ..Style::default()
    })
}

/// Bigger ones, which earlier settings may hold, would be made but never shown.
const THUMB_SIZES: [ThumbSize; 2] = [ThumbSize::Normal, ThumbSize::Large];

/// Height of the tallest page, so the dialog does not change size when another tab is chosen.
const PAGE_HEIGHT: f32 = 440.0;
/// Wide enough for four tabs and the shortcuts list with its names, keys and buttons in one row.
const DIALOG_WIDTH: f32 = 600.0;
/// Wide enough for the longest caption name in every language.
const CAPTION_WIDTH: f32 = 200.0;

/// The tabs of the settings dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsPage {
    #[default]
    Appearance,
    Views,
    Behavior,
    Shortcuts,
}

impl SettingsPage {
    pub const ALL: [Self; 4] = [Self::Appearance, Self::Views, Self::Behavior, Self::Shortcuts];

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => tr("Appearance"),
            Self::Views => tr("Views"),
            Self::Behavior => tr("Behavior"),
            Self::Shortcuts => tr("Shortcuts"),
        }
    }
}

pub fn thumb_size_from_index(index: u8) -> ThumbSize {
    THUMB_SIZES.get(usize::from(index)).copied().unwrap_or(ThumbSize::Large)
}

/// Name of the text token (`type.list`) the file list is drawn in; only it follows the zoom of the list.
pub const LIST_TYPE: &str = "type.list";
const LIST_TYPE_KEY: &str = "list";

/// The theme of a style plus the list text token: the body text scaled by `list_scale`, everything else unchanged.
pub fn theme_for(look: Look, dark: bool, list_scale: f32) -> Theme {
    let mut theme = crate::palette::apply(look, dark);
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
    [true, false].map(|dark| theme_for(Look::Mykrut, dark, 1.0)).into()
}

impl FileManager {
    pub(crate) fn apply_settings(&mut self, msg: &Msg) -> Task<Msg> {
        match msg {
            Msg::OpenSettings => self.settings_open = true,
            Msg::OpenSettingsAt(page) => {
                self.settings_open = true;
                self.settings_page = *page;
            }
            Msg::CloseSettings => {
                self.settings_open = false;
                self.shortcut_edit.capturing = None;
                self.caption_menu = false;
            }
            Msg::SettingsPage(page) => {
                self.settings_page = *page;
                self.shortcut_edit.capturing = None;
            }
            Msg::SetLook(look) => return self.set_look(*look),
            Msg::SetThemeMode(mode) => return self.set_theme_mode(*mode),
            Msg::SetSystemAccent(on) => {
                self.system_accent = *on;
                self.persist();
                return self.theme_task();
            }
            Msg::SetThumbSize(index) => {
                self.thumb_size_index = *index;
                self.thumbs.size = thumb_size_from_index(*index);
                self.thumbs.clear();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::SetThumbLimit(limit) => {
                self.thumbs.limit = *limit;
                self.thumbs.clear();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::ResizeColumn(column, width) => {
                if let Some(slot) = self.col_widths.get_mut(column.index()) {
                    *slot = column.clamp_width(*width);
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
            Msg::SetLanguage(choice) => {
                self.language = *choice;
                crate::i18n::set_language(choice.resolve());
                self.places = crate::places::standard_places();
                self.side_tree.translate_roots(self.show_hidden);
                self.persist();
            }
            Msg::SetColumn(column, visible) => {
                if let Some(slot) = self.columns.get_mut(column.index()) {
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
        let page = match self.settings_page {
            SettingsPage::Appearance => self.appearance_page(cx),
            SettingsPage::Views => self.views_page(cx),
            SettingsPage::Behavior => self.behavior_page(cx),
            SettingsPage::Shortcuts => self.shortcuts_page(cx),
        };
        let content = crate::dialog_fit::page(cx, "set-page", PAGE_HEIGHT, page);
        let selected = SettingsPage::ALL
            .iter()
            .position(|p| *p == self.settings_page)
            .unwrap_or(0);
        let pages = tabs(cx, "set-pages", SettingsPage::ALL.map(SettingsPage::label), selected)
            .on_select(content, |i| {
                Msg::SettingsPage(SettingsPage::ALL.get(i).copied().unwrap_or_default())
            });
        let body = [
            crate::dialog_fit::page_scrolls(pages),
            crate::dialogs::footer(
                cx,
                "set-buttons",
                [button(cx, "set-close", tr("Close"))
                    .primary()
                    .on_press(Msg::CloseSettings)],
            ),
        ];
        dismissable(
            dialog_with_width(cx, "settings-dialog", tr("Settings"), DIALOG_WIDTH, body),
            Msg::CloseSettings,
        )
    }

    fn appearance_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let theme = radio_group(
            cx,
            "set-theme",
            tr("Theme"),
            ThemeMode::ALL.map(ThemeMode::label),
            ThemeMode::ALL.iter().position(|m| *m == self.theme_mode()),
        )
        .horizontal()
        .on_select(|i| Msg::SetThemeMode(ThemeMode::ALL.get(i).copied().unwrap_or_default()));
        let look = radio_group(
            cx,
            "set-look",
            tr("Style"),
            Look::ALL.map(Look::label),
            Look::ALL.iter().position(|look| *look == self.look),
        )
        .horizontal()
        .on_select(|i| Msg::SetLook(Look::ALL.get(i).copied().unwrap_or_default()));
        let accent = checkbox(
            cx,
            "set-accent",
            tr("Use the accent color of the desktop"),
            self.system_accent,
        )
        .on_toggle(Msg::SetSystemAccent);
        let icons = radio_group(
            cx,
            "set-icons",
            tr("File icons"),
            IconStyle::ALL.map(IconStyle::label),
            IconStyle::ALL.iter().position(|s| *s == self.icon_style),
        )
        .horizontal()
        .on_select(|i| Msg::SetIconStyle(IconStyle::ALL.get(i).copied().unwrap_or_default()));
        let choices: Vec<LanguageChoice> = LanguageChoice::all().collect();
        let language = radio_group(
            cx,
            "set-language",
            tr("Language"),
            choices.iter().map(|c| c.label()),
            choices.iter().position(|c| *c == self.language),
        )
        .horizontal()
        .on_select(move |i| Msg::SetLanguage(choices.get(i).copied().unwrap_or_default()));
        vec![
            section_title("set-language-title", tr("Language")),
            language,
            section_title("set-theme-title", tr("Theme")),
            theme,
            look,
            accent,
            section_title("set-icons-title", tr("File icons")),
            icons,
            section_title("set-window-title", tr("Window")),
            checkbox(cx, "set-menu-bar", tr("Show the menu bar"), self.show_menu_bar).on_toggle(Msg::SetMenuBar),
        ]
    }

    fn views_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let item = slider(
            "set-item",
            tr("Size of icons in the grid"),
            f64::from(self.item_size),
            64.0..=256.0,
        )
        .step(16.0)
        .on_change(|v| Msg::SetItemSize(v as u32));
        let column = |column: Column| {
            checkbox(
                cx,
                &format!("set-col-{}", column.key()),
                column.label(),
                self.column_shown(column),
            )
            .on_toggle(move |v| Msg::SetColumn(column, v))
        };
        let (first, second) = Column::ALL.split_at(Column::ALL.len() / 2);
        let columns = [("set-columns", first), ("set-columns-more", second)]
            .map(|(key, part)| row(cx, key, Space::Md, part.iter().map(|c| column(*c))));
        let [columns, more_columns] = columns;
        vec![
            section_title("set-files-title", tr("Files")),
            checkbox(cx, "set-hidden", tr("Show hidden files"), self.show_hidden).on_toggle(Msg::ShowHidden),
            checkbox(
                cx,
                "set-folders-first",
                tr("Sort folders before files"),
                self.behavior.folders_first,
            )
            .on_toggle(Msg::SetFoldersFirst),
            checkbox(
                cx,
                "set-expandable",
                tr("Expandable folders in the list view"),
                self.behavior.expandable,
            )
            .on_toggle(Msg::SetExpandable),
            section_title("set-view-title", tr("Open new folders as")),
            radio_group(
                cx,
                "set-view",
                tr("Open new folders as"),
                ViewMode::ALL.map(ViewMode::label),
                ViewMode::ALL.iter().position(|v| *v == self.default_view),
            )
            .horizontal()
            .on_select(|i| Msg::SetDefaultView(ViewMode::ALL.get(i).copied().unwrap_or_default())),
            section_title("set-col-title", tr("List columns")),
            columns,
            more_columns,
            section_title("set-item-title", tr("Size of icons in the grid")),
            item,
            section_title("set-caption-title", tr("Captions in the grid")),
            dropdown(
                cx,
                "set-grid-caption",
                tr("Captions in the grid"),
                &GridCaption::ALL.map(|c| c.label().to_owned()),
                DropdownState {
                    open: self.caption_menu,
                    selected: Some(usize::from(self.behavior.grid_caption.index())),
                    disabled: false,
                },
                CAPTION_WIDTH,
                Msg::GridCaptionMenu,
            ),
            section_title("set-date-title", tr("Dates in the list")),
            radio_group(
                cx,
                "set-date-format",
                tr("Dates in the list"),
                DateFormat::ALL.map(DateFormat::label),
                DateFormat::ALL.iter().position(|f| *f == self.behavior.date_format),
            )
            .horizontal()
            .on_select(|i| Msg::SetDateFormat(DateFormat::ALL.get(i).copied().unwrap_or_default())),
        ]
    }

    fn behavior_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let thumbs = radio_group(
            cx,
            "set-thumbs",
            tr("Resolution of thumbnails"),
            ["128", "256"],
            THUMB_SIZES.iter().position(|size| *size == self.thumbs.size),
        )
        .horizontal()
        .on_select(|i| Msg::SetThumbSize(i as u8));
        let scripts = radio_group(
            cx,
            "set-scripts",
            tr("Executable text files"),
            ScriptAction::ALL.map(ScriptAction::label),
            ScriptAction::ALL.iter().position(|a| *a == self.behavior.scripts),
        )
        .horizontal()
        .on_select(|i| Msg::SetScriptAction(ScriptAction::ALL.get(i).copied().unwrap_or_default()));
        vec![
            section_title("set-behavior-title", tr("Opening")),
            checkbox(
                cx,
                "set-single-click",
                tr("Open items with a single click"),
                self.behavior.single_click,
            )
            .on_toggle(Msg::SetSingleClick),
            checkbox(
                cx,
                "set-restore-tabs",
                tr("Reopen the tabs of the last session at start"),
                self.behavior.restore_tabs,
            )
            .on_toggle(Msg::SetRestoreTabs),
            checkbox(
                cx,
                "set-answer-show",
                tr("Answer \"Show in folder\" of other programs"),
                self.behavior.answer_show,
            )
            .on_toggle(Msg::SetAnswerShow),
            section_title("set-scripts-title", tr("Executable text files")),
            scripts,
            section_title("set-typing-title", tr("Typing in a folder")),
            radio_group(
                cx,
                "set-typing",
                tr("Typing in a folder"),
                Typing::ALL.map(Typing::label),
                Typing::ALL.iter().position(|t| *t == self.behavior.typing),
            )
            .horizontal()
            .on_select(|i| Msg::SetTyping(Typing::ALL.get(i).copied().unwrap_or_default())),
            section_title("set-refresh-title", tr("Folders")),
            checkbox(
                cx,
                "set-auto-refresh",
                tr("Refresh automatically when files change"),
                self.auto_refresh,
            )
            .on_toggle(Msg::SetAutoRefresh),
            section_title("set-count-title", tr("Count items in folders")),
            radio_group(
                cx,
                "set-count",
                tr("Count items in folders"),
                Reach::ALL.map(Reach::label),
                Reach::ALL.iter().position(|c| *c == self.dir_counts.mode),
            )
            .horizontal()
            .on_select(|i| Msg::SetCountItems(Reach::ALL.get(i).copied().unwrap_or_default())),
            section_title("set-thumbnails-title", tr("Show thumbnails")),
            radio_group(
                cx,
                "set-thumbnails",
                tr("Show thumbnails"),
                Reach::ALL.map(Reach::label),
                Reach::ALL.iter().position(|c| *c == self.thumbs.reach),
            )
            .horizontal()
            .on_select(|i| Msg::SetThumbnails(Reach::ALL.get(i).copied().unwrap_or_default())),
            section_title("set-thumb-limit-title", tr("Largest file with a thumbnail")),
            radio_group(
                cx,
                "set-thumb-limit",
                tr("Largest file with a thumbnail"),
                ThumbLimit::ALL.map(ThumbLimit::label),
                ThumbLimit::ALL.iter().position(|l| *l == self.thumbs.limit),
            )
            .horizontal()
            .on_select(|i| Msg::SetThumbLimit(ThumbLimit::ALL.get(i).copied().unwrap_or_default())),
            section_title("set-thumb-title", tr("Resolution of thumbnails (px)")),
            thumbs,
            muted("set-note", tr("Thumbnails are cached in ~/.cache/thumbnails")),
        ]
    }
}
