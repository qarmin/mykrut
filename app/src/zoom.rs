//! Item zoom (grid item size and list row height) and saving the view settings.

use tracing::warn;
use zelazo::app::Task;

use crate::{
    model::{FileManager, Msg},
    tab::ViewMode,
    view::{ITEM_SIZE_RANGE, ROW_HEIGHT, ROW_HEIGHT_RANGE},
};

impl FileManager {
    pub(crate) fn text_scale(&self) -> f32 {
        self.list_zoom()
    }

    pub(crate) fn text_size_sum(&self) -> u32 {
        crate::settings_ui::theme_for(self.look, self.dark_theme, self.text_scale())
            .typography
            .get("list")
            .map_or(0, |t| t.size as u32)
    }

    /// The theme is replaced only when a zoom step changes the rounded list text size, not on every wheel notch.
    pub(crate) fn text_theme_task(&mut self) -> Task<Msg> {
        let size = self.text_size_sum();
        if size == self.themed_text_size {
            return Task::none();
        }
        self.themed_text_size = size;
        self.theme_task()
    }

    /// Small wheel steps must add up, so the unrounded size is kept and the shown one is rounded from it.
    fn zoom_rows(&mut self, scale: f32) {
        self.row_exact = (self.row_exact * scale).clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1);
        self.row_px = self.row_exact.round();
    }

    fn zoom_items(&mut self, scale: f32) {
        self.item_exact = (self.item_exact * scale).clamp(ITEM_SIZE_RANGE.0, ITEM_SIZE_RANGE.1);
        self.item_size = self.item_exact.round() as u32;
    }

    pub(crate) fn set_item_size(&mut self, px: u32) {
        self.item_size = px.clamp(ITEM_SIZE_RANGE.0 as u32, ITEM_SIZE_RANGE.1 as u32);
        self.item_exact = self.item_size as f32;
    }

    pub(crate) fn set_row_px(&mut self, px: f32) {
        self.row_exact = px.clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1);
        self.row_px = self.row_exact.round();
    }

    pub(crate) fn apply_zoom(&mut self, msg: &Msg) {
        match *msg {
            Msg::ZoomReset => {
                match self.tab().mode {
                    ViewMode::List | ViewMode::Compact => self.set_row_px(ROW_HEIGHT),
                    ViewMode::Grid => self.set_item_size(crate::settings::DEFAULT_GRID_PX),
                }
                self.persist();
            }
            Msg::Zoom(delta) => {
                match self.tab().mode {
                    ViewMode::List | ViewMode::Compact => self.zoom_rows(1.0 + delta as f32 / 128.0),
                    ViewMode::Grid => self.set_item_size((self.item_size as i32 + delta).max(0) as u32),
                }
                self.persist();
            }
            Msg::ZoomBy(scale) => {
                match self.tab().mode {
                    ViewMode::List | ViewMode::Compact => self.zoom_rows(scale),
                    ViewMode::Grid => self.zoom_items(scale),
                }
                self.persist();
            }
            Msg::SetZoom(value) => {
                match self.tab().mode {
                    ViewMode::List | ViewMode::Compact => self.set_row_px(value),
                    ViewMode::Grid => self.set_item_size(value as u32),
                }
                self.persist();
            }
            _ => {}
        }
    }

    pub(crate) fn persist(&self) {
        if let Err(e) = crate::settings::save(&self.settings_now()) {
            warn!(error = %e, "could not save settings");
        }
    }

    /// Settles that this window works with every setting it shares with the file.
    pub(crate) fn agree_on_settings(&self) {
        if let Some(path) = crate::settings::settings_path() {
            crate::config_file::agree(&path, &self.settings_now());
        }
    }

    fn settings_now(&self) -> crate::settings::PersistedSettings {
        let mut settings = crate::settings::load();
        settings.show_hidden = self.show_hidden;
        (settings.sort_key, settings.sort_order) = self.default_sort.indexes();
        settings.folder_sorts = self
            .folder_sorts
            .iter()
            .map(|(path, sort)| (path.to_string_lossy().into_owned(), sort.indexes()))
            .collect();
        settings.dark_theme = self.dark_theme;
        self.look.name().clone_into(&mut settings.look);
        settings.follow_system_theme = self.follow_system_theme;
        settings.system_accent = self.system_accent;
        settings.thumb_size = self.thumb_size_index;
        settings.grid_px = self.item_size;
        settings.list_row_px = self.row_px;
        settings.watch_folders = self.auto_refresh;
        settings.show_menu_bar = self.show_menu_bar;
        settings.show_sidebar = self.show_sidebar;
        settings.details_pane = self.show_details;
        settings.single_click = self.behavior.single_click;
        settings.folders_first = self.behavior.folders_first;
        settings.expandable_folders = self.behavior.expandable;
        settings.answer_show = self.behavior.answer_show;
        settings.executable_scripts = self.behavior.scripts.index();
        settings.typing = self.behavior.typing.index();
        settings.grid_caption = self.behavior.grid_caption.index();
        settings.date_format = self.behavior.date_format.index();
        settings.count_items = self.dir_counts.mode.index();
        settings.thumbnails = self.thumbs.reach.index();
        settings.thumbnail_limit = self.thumbs.limit.index();
        settings.col_widths = self.col_widths.to_vec();
        settings.col_order = crate::column_order::saved_order(&self.column_order);
        settings.sidebar_width = self.sidebar_px.round() as u32;
        settings.sidebar_tree = self.side_tree.mode == crate::side_tree::SidebarMode::Tree;
        settings.split_ratio = self.split_ratio;
        settings.icon_style = self.icon_style.setting();
        settings.language = self.language.setting();
        [
            settings.col_size_visible,
            settings.col_modified_visible,
            settings.col_kind_visible,
            settings.col_permissions_visible,
            settings.col_owner_visible,
            settings.col_group_visible,
            settings.col_starred_visible,
            settings.col_created_visible,
            settings.col_accessed_visible,
        ] = self.columns;
        settings.view_mode = self.default_view.index();
        settings.folder_views = self
            .folder_views
            .iter()
            .map(|(path, mode)| (path.to_string_lossy().into_owned(), mode.index()))
            .collect();
        settings
    }
}
