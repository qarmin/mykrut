//! Persisted user settings (theme, view mode, hidden toggle, sort).
//!
//! Lives at `$XDG_CONFIG_HOME/fm/data/settings.toml`. Missing / malformed file
//! is treated as "use defaults" - we never panic on user data.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSettings {
    #[serde(default = "default_true")]
    pub dark_theme: bool,
    /// Light or dark as the desktop prefers; `dark_theme` keeps the fixed choice for when this is turned off.
    #[serde(default)]
    pub follow_system_theme: bool,
    /// The accent color of the desktop instead of the theme's own.
    #[serde(default)]
    pub system_accent: bool,
    /// 0=list, 1=gallery. View mode is decoupled from element size since
    /// v0.2 - old configs with values 1..4 are migrated to `gallery+item_size`.
    #[serde(default)]
    pub view_mode: u8,
    /// Discrete element-size step shared by list + gallery (1..=7, default 3).
    #[serde(default = "default_item_size")]
    pub item_size: u8,
    #[serde(default)]
    pub show_hidden: bool,
    /// Grid item size in pixels (64..=256).
    #[serde(default = "default_grid_px")]
    pub grid_px: u32,
    /// Row height of the list view in logical pixels.
    #[serde(default = "default_list_row_px")]
    pub list_row_px: f32,
    /// 0=name, 1=size, 2=mtime, 3=kind
    #[serde(default)]
    pub sort_key: u8,
    /// 0=asc, 1=desc
    #[serde(default)]
    pub sort_order: u8,
    /// Folders ordered differently from the default: path to (key, order) as `sort_key` and `sort_order`.
    #[serde(default)]
    pub folder_sorts: std::collections::BTreeMap<String, (u8, u8)>,
    /// The view last chosen in a folder: path to `view_mode`.
    #[serde(default)]
    pub folder_views: std::collections::BTreeMap<String, u8>,
    /// Watch the shown folders (inotify) and reload them when they change, like Nautilus and Nemo. A new key: the
    /// old `auto_refresh` was off by default and saved as such in every settings file.
    #[serde(default = "default_true")]
    pub watch_folders: bool,
    #[serde(default = "default_true")]
    pub show_menu_bar: bool,
    #[serde(default)]
    pub details_pane: bool,
    #[serde(default = "default_true")]
    pub show_sidebar: bool,
    #[serde(default)]
    pub single_click: bool,
    #[serde(default = "default_true")]
    pub folders_first: bool,
    #[serde(default)]
    pub expandable_folders: bool,
    /// Answer "Show in folder" of other programs over D-Bus (`org.freedesktop.FileManager1`).
    #[serde(default = "default_true")]
    pub answer_show: bool,
    /// What opening an executable text file does, `ScriptAction` index: 0=ask, 1=run, 2=open as text.
    #[serde(default)]
    pub executable_scripts: u8,
    /// What a letter typed in a folder does, `behavior::Typing` index: 0=select a matching name, 1=start a search.
    #[serde(default)]
    pub typing: u8,
    /// The line under a name in the grid view, `GridCaption` index: 0=nothing, 1=size, 2=modified, 3=type.
    #[serde(default)]
    pub grid_caption: u8,
    /// How the list writes dates, `DateFormat` index: 0=short (Today 10:21), 1=full (2026-12-22 10:21).
    #[serde(default)]
    pub date_format: u8,
    /// Item counts of folders in the Size column, `Reach` index: 0=local folders only, 1=all, 2=never.
    #[serde(default)]
    pub count_items: u8,
    /// Which folders get thumbnails, `Reach` index like `count_items`.
    #[serde(default)]
    pub thumbnails: u8,
    /// The largest file that gets a thumbnail, `ThumbLimit` index: 0=any size, 1=10 MB, 2=100 MB, 3=1 GB.
    #[serde(default)]
    pub thumbnail_limit: u8,
    #[serde(default = "default_window_size")]
    pub window_size: (u32, u32),
    /// The window was maximized when it was last closed; `window_size` stays the size it returns to.
    #[serde(default)]
    pub window_maximized: bool,
    /// The top left of the window on the desktop; missing on Wayland, which does not tell it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_position: Option<(i32, i32)>,
    /// The sidebar shows the folder tree instead of the places.
    #[serde(default)]
    pub sidebar_tree: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,
    /// Share of the width the left pane takes in the split view.
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
    /// Generated-thumbnail resolution: 0=Normal 1=Large 2=X-Large 3=XX-Large.
    #[serde(default = "default_thumb_size")]
    pub thumb_size: u8,
    /// File icon style, `IconStyle` index: 0=colored (default), 1=monochrome, 2=system theme.
    #[serde(default)]
    pub icon_style: u8,
    /// `LanguageChoice` setting: 0 follows the system locale, then 1 + the language index.
    #[serde(default)]
    pub language: u8,
    /// List-view column visibility (Name is always shown).
    #[serde(default = "default_true")]
    pub col_size_visible: bool,
    #[serde(default = "default_true")]
    pub col_modified_visible: bool,
    #[serde(default = "default_true")]
    pub col_kind_visible: bool,
    #[serde(default)]
    pub col_permissions_visible: bool,
    #[serde(default)]
    pub col_owner_visible: bool,
    #[serde(default)]
    pub col_group_visible: bool,
    #[serde(default)]
    pub col_starred_visible: bool,
    #[serde(default)]
    pub col_created_visible: bool,
    #[serde(default)]
    pub col_accessed_visible: bool,
    /// Widths in pixels of the columns in `columns::Column::index` order; older files have only the first ones.
    #[serde(default = "default_col_widths")]
    pub col_widths: Vec<f32>,
    /// The columns from left to right by `columns::Column::index`; empty is the default order.
    #[serde(default)]
    pub col_order: Vec<u8>,
    /// Upper bound on RAM held by loaded thumbnails, in MiB. Once reached, more
    /// images simply stop loading (they fall back to the generic icon) so a
    /// folder with thousands of large images can't exhaust memory. 0 = no cap.
    #[serde(default = "default_thumb_mem_budget_mb")]
    pub thumb_mem_budget_mb: u32,
    /// Commands typed in the "Open with" dialog, most recent first.
    #[serde(default)]
    pub custom_commands: Vec<String>,
    /// Reopen the tabs of the last session when started without a folder.
    #[serde(default)]
    pub restore_tabs: bool,
    /// The folders of the open tabs while `restore_tabs` is on, see `session::Session`.
    #[serde(default)]
    pub session_tabs: Vec<String>,
    #[serde(default)]
    pub session_active: usize,
    #[serde(default)]
    pub session_split: Option<[usize; 2]>,
}

pub fn default_col_widths() -> Vec<f32> {
    crate::columns::Column::BY_INDEX
        .map(crate::columns::Column::default_width)
        .to_vec()
}

fn default_thumb_mem_budget_mb() -> u32 {
    2048 // 2 GiB
}

fn default_thumb_size() -> u8 {
    2 // X-Large (512px), matches the previous hard-coded value
}

pub const DEFAULT_GRID_PX: u32 = 128;

fn default_list_row_px() -> f32 {
    crate::view::ROW_HEIGHT
}

fn default_grid_px() -> u32 {
    DEFAULT_GRID_PX
}

pub const DEFAULT_SPLIT_RATIO: f32 = 0.5;

fn default_split_ratio() -> f32 {
    DEFAULT_SPLIT_RATIO
}

fn default_sidebar_width() -> u32 {
    220
}

fn default_item_size() -> u8 {
    3
}

fn default_true() -> bool {
    true
}

fn default_window_size() -> (u32, u32) {
    (1100, 700)
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            dark_theme: true,
            follow_system_theme: false,
            system_accent: false,
            view_mode: 0,
            item_size: default_item_size(),
            show_hidden: false,
            grid_px: default_grid_px(),
            list_row_px: default_list_row_px(),
            sort_key: 0,
            sort_order: 0,
            folder_sorts: std::collections::BTreeMap::new(),
            folder_views: std::collections::BTreeMap::new(),
            watch_folders: true,
            show_menu_bar: true,
            show_sidebar: true,
            details_pane: false,
            single_click: false,
            folders_first: true,
            expandable_folders: false,
            answer_show: true,
            executable_scripts: 0,
            typing: 0,
            grid_caption: 0,
            date_format: 0,
            count_items: 0,
            thumbnails: 0,
            thumbnail_limit: 0,
            window_size: default_window_size(),
            window_maximized: false,
            window_position: None,
            sidebar_width: default_sidebar_width(),
            sidebar_tree: false,
            split_ratio: default_split_ratio(),
            thumb_size: default_thumb_size(),
            icon_style: 0,
            language: 0,
            col_size_visible: true,
            col_modified_visible: true,
            col_kind_visible: true,
            col_permissions_visible: false,
            col_owner_visible: false,
            col_group_visible: false,
            col_starred_visible: false,
            col_created_visible: false,
            col_accessed_visible: false,
            col_widths: default_col_widths(),
            col_order: Vec::new(),
            thumb_mem_budget_mb: default_thumb_mem_budget_mb(),
            custom_commands: Vec::new(),
            restore_tabs: false,
            session_tabs: Vec::new(),
            session_active: 0,
            session_split: None,
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_CONFIG: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The XDG config home; tests give every test thread its own so parallel tests cannot see each other's settings.
pub fn config_home() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(dir) = TEST_CONFIG.with(|c| c.borrow().clone()) {
        return Some(dir);
    }
    dirs::config_dir()
}

fn settings_path() -> Option<PathBuf> {
    let dir = config_home()?.join("mykrut").join("data");
    Some(dir.join("settings.toml"))
}

/// Puts a copy of `file` where the settings are read from.
pub fn seed(file: &Path) -> std::io::Result<()> {
    let Some(target) = settings_path() else { return Ok(()) };
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(file, target).map(drop)
}

pub fn load() -> PersistedSettings {
    let Some(path) = settings_path() else {
        return PersistedSettings::default();
    };
    let waiting = crate::write_later::waiting(&path).map(|text| text.to_string());
    let Some(text) = waiting.or_else(|| std::fs::read_to_string(&path).ok()) else {
        debug!("settings file not found, using defaults");
        return PersistedSettings::default();
    };
    match toml::from_str::<PersistedSettings>(&text) {
        Ok(s) => {
            debug!(?s, "settings loaded");
            s
        }
        Err(err) => {
            warn!(?err, "malformed settings.toml, using defaults");
            PersistedSettings::default()
        }
    }
}

/// The file is written on a worker (`write_later`); [`load`] already gives what was saved.
pub fn save(s: &PersistedSettings) -> std::io::Result<()> {
    let Some(path) = settings_path() else {
        return Err(std::io::Error::other("no XDG config dir"));
    };
    let text = toml::to_string_pretty(s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::write_later::write(path, text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_defaults() {
        let s = PersistedSettings::default();
        let text = toml::to_string_pretty(&s).unwrap();
        let parsed: PersistedSettings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.dark_theme, s.dark_theme);
        assert_eq!(parsed.view_mode, s.view_mode);
        assert_eq!(parsed.window_size, s.window_size);
    }

    #[test]
    fn missing_fields_use_default() {
        let text = "
            dark_theme = false
        ";
        let parsed: PersistedSettings = toml::from_str(text).unwrap();
        assert!(!parsed.dark_theme);
        assert_eq!(parsed.view_mode, 0);
        assert_eq!(parsed.window_size, (1100, 700));
    }
}
