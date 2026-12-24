//! Building the model at start: settings from disk, the first tab, places and services.

use std::path::PathBuf;

use zelazo::{
    app::{Inbox, WindowPlacement},
    raster::SharedAssets,
};

use crate::{
    listing::Sort,
    model::{FileManager, SCRIPTS_SUBDIR, SPLIT_RATIO_RANGE},
    places::standard_places,
    settings_ui::thumb_size_from_index,
    tab::{Tab, ViewMode},
    thumbs::Thumbs,
    view::ROW_HEIGHT_RANGE,
};

impl FileManager {
    pub fn new(start: PathBuf) -> Self {
        let persisted = crate::settings::open();
        crate::icons::set_style(crate::icons::IconStyle::from_setting(persisted.icon_style));
        let look: crate::look::Look = persisted.look.parse().unwrap_or_default();
        crate::icons::set_folder_color(look.folder_color());
        // the programs installed here must not change what the tests see
        #[cfg(not(test))]
        mykrut_core::thumbnails::use_thumbnailers(crate::mock::is_mock());
        let language = crate::i18n::LanguageChoice::from_setting(persisted.language);
        crate::i18n::set_language(language.resolve());
        let inbox = Inbox::new();
        let mut first = Tab::new(0, start);
        let default_view = ViewMode::from_index(persisted.view_mode);
        let folder_views: std::collections::HashMap<_, _> = persisted
            .folder_views
            .iter()
            .map(|(path, &mode)| (std::path::PathBuf::from(path), ViewMode::from_index(mode)))
            .collect();
        first.mode = folder_views.get(&first.current).copied().unwrap_or(default_view);
        let mut app = Self {
            places: standard_places(),
            root_space: crate::places::root_space(),
            tabs: vec![first],
            active: 0,
            next_tab_id: 1,
            closed_tabs: Vec::new(),
            show_hidden: persisted.show_hidden,
            default_sort: Sort::from_indexes(persisted.sort_key, persisted.sort_order),
            folder_sorts: persisted
                .folder_sorts
                .iter()
                .map(|(path, &(key, order))| (std::path::PathBuf::from(path), Sort::from_indexes(key, order)))
                .collect(),
            folder_views,
            default_view,
            dialog: None,
            dialog_text: String::new(),
            password_shown: false,
            bulk: crate::bulk::BulkForm::default(),
            compress_password: String::new(),
            menu: None,
            status_note: None,
            band: None,
            band_base: None,
            band_edge: crate::band_edge::Edge::default(),
            band_edge_layout: None,
            band_ticking: false,
            templates_dir: dirs::template_dir(),
            scripts_dir: dirs::data_dir().map(|d| d.join(SCRIPTS_SUBDIR)),
            action_dirs: crate::user_actions_ui::action_dirs(),
            press: crate::pointer::Press::default(),
            drag_files: false,
            drag_paths: Vec::new(),
            drag_op: crate::drop_op::DropOp::Auto,
            drag_origin: (0.0, 0.0),
            drag_pointer: None,
            drag_from: std::path::PathBuf::new(),
            drag_ghost: None,
            drag_out: crate::drag_out::OutDrag::Inside,
            drop_target: None,
            drop_pane: None,
            drop_tab: None,
            drop_place: None,
            drop_bookmark: false,
            bookmark_drag: None,
            leaving: false,
            shared_stamps: crate::config_file::Stamps::default(),
            deleting: Vec::new(),
            window_focused: true,
            last_notice: None,
            chooser: None,
            drag_folders: false,
            error: None,
            inbox,
            clipboard: crate::held_files::HeldFiles::default(),
            system_clipboard: crate::paste_text::SystemClipboard::default(),
            window_title: String::new(),
            transfers: Vec::new(),
            archive_jobs: Vec::new(),
            transfer_history: std::collections::VecDeque::new(),
            next_transfer_id: 0,
            thumbs: Thumbs::new(SharedAssets::new(), persisted.thumb_mem_budget_mb)
                .with_size(thumb_size_from_index(persisted.thumb_size))
                .with_reach(crate::dir_counts::Reach::from_index(persisted.thumbnails))
                .with_limit(crate::thumb_limit::ThumbLimit::from_index(persisted.thumbnail_limit)),
            dir_counts: crate::dir_counts::DirCounts::new(crate::dir_counts::Reach::from_index(persisted.count_items)),
            item_size: persisted.grid_px.clamp(64, 256),
            zoom_wheel: crate::wheel::Wheel::default(),
            tab_wheel: crate::wheel::Wheel::default(),
            row_px: persisted
                .list_row_px
                .clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1)
                .round(),
            themed_text_size: 0,
            row_exact: persisted.list_row_px.clamp(ROW_HEIGHT_RANGE.0, ROW_HEIGHT_RANGE.1),
            item_exact: persisted.grid_px.clamp(64, 256) as f32,
            undo_stuck: None,
            undo_queue: crate::undo::UndoQueue::default(),
            undo_stack: Vec::new(),
            undo_offer: false,
            redo_stack: Vec::new(),
            dark_theme: persisted.dark_theme,
            look,
            follow_system_theme: persisted.follow_system_theme,
            system_accent: persisted.system_accent,
            thumb_size_index: persisted.thumb_size,
            settings_open: false,
            settings_page: crate::settings_ui::SettingsPage::default(),
            caption_menu: false,
            bookmarks: crate::bookmarks::load(),
            gtk_bookmarks: crate::gtk_bookmarks::load(),
            starred: crate::path_set::PathSet::load(crate::starred::FILE_NAME),
            pinned: crate::path_set::PathSet::load(crate::pinned::FILE_NAME),
            folder_colors: crate::folder_color::load(),
            folder_pictures: crate::folder_picture::load(),
            servers: crate::servers::load(),
            connecting: Vec::new(),
            properties: None,
            preview: None,
            preview_loads: crate::preview::Loads::default(),
            columns: crate::columns::shown_in(&persisted),
            col_widths: crate::columns::widths_in(&persisted),
            column_order: crate::column_order::order_in(&persisted),
            column_drag: None,
            // SAFETY: geteuid has no preconditions and cannot fail.
            is_root: unsafe { libc::geteuid() } == 0,
            auto_refresh: persisted.watch_folders,
            show_menu_bar: persisted.show_menu_bar,
            show_sidebar: persisted.show_sidebar,
            show_details: persisted.details_pane,
            details_media: crate::details_pane::DetailsMedia::default(),
            behavior: crate::behavior::Behavior::from_settings(&persisted),
            saved_session: crate::session::Session::from_settings(&persisted),
            plain_press: false,
            shortcut_edit: crate::shortcuts_ui::ShortcutEdit::default(),
            keymap: crate::keymap::Keymap::load(crate::bookmarks::config_dir().as_deref()),
            menu_bar_state: zelazo::widgets::MenuBarState::default(),
            icon_style: crate::icons::IconStyle::from_setting(persisted.icon_style),
            language,
            watch: crate::watcher::Watch::default(),
            watch_dirty: std::collections::BTreeSet::new(),
            devices: Vec::new(),
            devices_watched: false,
            devices_listing: false,
            show_service: None,
            awaits_request: false,
            trash_full: crate::places::trash_has_items(),
            disk_asked: false,
            text_menu: zelazo::widgets::TextMenuState::default(),
            window_seen: crate::window_state::Seen::default(),
            saved_window: WindowPlacement {
                width: persisted.window_size.0,
                height: persisted.window_size.1,
                position: persisted.window_position,
                maximized: persisted.window_maximized,
            },
            open_with: None,
            folder_pick: None,
            pick_last_dir: None,
            split: None,
            split_tab: None,
            split_ratio: persisted.split_ratio.clamp(SPLIT_RATIO_RANGE.0, SPLIT_RATIO_RANGE.1),
            sidebar_px: persisted.sidebar_width.clamp(120, 500) as f32,
            side_tree: crate::side_tree::SideTree::new(if persisted.sidebar_tree {
                crate::side_tree::SidebarMode::Tree
            } else {
                crate::side_tree::SidebarMode::Places
            }),
        };
        app.shared_stamps = crate::shared_files::stamps();
        app.themed_text_size = app.text_size_sum();
        app
    }
}
