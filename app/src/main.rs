// Translation templates (i18n::trf) use `{name}` placeholders outside format macros on purpose.
#![allow(clippy::literal_string_with_formatting_args)]

mod about;
mod actions;
mod apart;
mod archive;
mod archive_jobs;
mod archive_run;
mod band;
mod band_edge;
mod behavior;
mod bookmark_drag;
mod bookmark_edit;
mod bookmarks;
mod bulk;
mod bulk_facts;
mod bulk_view;
mod busy_programs;
mod chmod_edit;
mod chmod_tree;
mod chooser;
mod chooser_save;
mod cli;
mod column_order;
mod columns;
mod command;
mod config_file;
mod conflict_sides;
mod connect_dialog;
mod connect_recent;
mod contents;
mod date_format;
mod default_app;
mod deleting;
mod details_pane;
mod device_error;
mod devices;
mod dialog_fit;
mod dialog_kind;
mod dialog_start;
mod dialogs;
mod dir_counts;
mod drag_out;
mod drop_op;
mod errors;
mod expand;
mod file_actions;
mod file_drag;
mod file_manager;
mod film;
mod film_home;
mod folder_bar;
mod folder_color;
mod folder_merge;
mod folder_pick;
mod folder_pick_view;
mod folder_picture;
mod folder_with;
mod format_util;
mod fs_atomic;
mod full_name;
mod gio;
mod gio_mount;
mod grab;
mod grid_caption;
mod grid_view;
mod gtk_bookmarks;
mod gvfs;
mod gvfs_watch;
mod held_files;
mod hidden_list;
mod hint;
mod history_menu;
mod i18n;
mod icon_files;
mod icons;
mod init;
mod key_focus;
mod key_menu;
mod keymap;
mod landing;
mod leaving;
mod list_view;
mod listing;
mod location_column;
mod logging;
mod look;
mod make_link;
mod menu;
mod menu_bar_ui;
mod menu_entries;
mod menu_icons;
mod mime_apps;
mod mime_names;
mod mock;
mod mock_chaos;
mod mock_images;
mod model;
mod mount_table;
mod moved_folders;
mod msg;
mod natural;
mod nav;
mod network;
mod notice;
mod open_in;
mod openwith;
mod palette;
mod palettes;
mod password_dialog;
mod paste_text;
mod path_bar;
mod path_set;
mod path_suggest;
mod phones;
mod pinned;
mod place_drop;
mod place_names;
mod placeholder;
mod places;
mod pointer;
mod preview;
mod preview_view;
mod props;
mod props_header;
mod props_tabs;
mod props_view;
mod recent_edit;
mod remote;
mod remote_uri;
mod rename_popover;
mod screen_ids;
mod screens;
mod screens_edit;
mod screens_empty;
mod screens_focus;
mod screens_help;
mod screens_i18n;
mod screens_more;
mod screens_preview;
mod screens_quick;
mod screens_sidebar;
mod screens_tabs;
mod screens_tree;
mod script_menu;
mod script_prompt;
mod scroll_goal;
mod scroll_memory;
mod search;
mod search_results;
mod search_walk;
mod selection;
mod server_login;
mod servers;
mod session;
mod settings;
mod settings_ui;
mod shared_files;
mod shares;
mod shortcuts_ui;
mod show_request;
mod show_service;
mod side_menu;
mod side_tree;
mod side_tree_menu;
mod side_tree_view;
mod spawn;
mod starred;
mod status_bar;
mod streaming;
mod tab;
mod tab_load;
mod tab_menu;
mod tab_mgmt;
mod tab_select;
mod tab_status;
mod tab_strip;
mod text_fields;
mod theme_mode;
mod thumb_art;
mod thumb_limit;
mod thumbs;
mod toolbar;
mod transfer;
mod transfer_history;
mod transfer_ui;
mod trash_failed;
mod trash_view;
mod type_ahead;
mod udisks;
mod undo;
mod undo_op;
mod usage_bar;
mod user_actions_ui;
mod view;
mod wallpaper;
mod watcher;
mod wheel;
mod window_state;
mod write_later;
mod zoom;
mod zoom_strip;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_chooser;
#[cfg(test)]
mod tests_clipboard;
#[cfg(test)]
mod tests_colors;
#[cfg(test)]
mod tests_disks;
#[cfg(test)]
mod tests_empty;
#[cfg(test)]
mod tests_expand;
#[cfg(test)]
mod tests_folder_color;
#[cfg(test)]
mod tests_folder_picture;
#[cfg(test)]
mod tests_folder_with;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_history_menu;
#[cfg(test)]
mod tests_i18n;
#[cfg(test)]
mod tests_idle;
#[cfg(test)]
mod tests_key_focus;
#[cfg(test)]
mod tests_keys;
#[cfg(test)]
mod tests_link;
#[cfg(test)]
mod tests_menus;
#[cfg(test)]
mod tests_nested;
#[cfg(test)]
mod tests_notice;
#[cfg(test)]
mod tests_open_with;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_ops_more;
#[cfg(test)]
mod tests_path_suggest;
#[cfg(test)]
mod tests_pick;
#[cfg(test)]
mod tests_place_drop;
#[cfg(test)]
mod tests_props;
#[cfg(test)]
mod tests_remote;
#[cfg(test)]
mod tests_rename;
#[cfg(test)]
mod tests_streaming;
#[cfg(test)]
mod tests_tabs;
#[cfg(test)]
mod tests_text_fields;
#[cfg(test)]
mod tests_theme;
#[cfg(test)]
mod tests_tree;
#[cfg(test)]
mod tests_tree_menu;

#[cfg(test)]
mod tests_band;
#[cfg(test)]
mod tests_behavior;
#[cfg(test)]
mod tests_bookmarks;
#[cfg(test)]
mod tests_bulk;
#[cfg(test)]
mod tests_columns;
#[cfg(test)]
mod tests_connect;
#[cfg(test)]
mod tests_counts;
#[cfg(test)]
mod tests_daily;
#[cfg(test)]
mod tests_daily_more;
#[cfg(test)]
mod tests_details;
#[cfg(test)]
mod tests_dialogs;
#[cfg(test)]
mod tests_drag;
#[cfg(test)]
mod tests_drag_out;
#[cfg(test)]
mod tests_drop_op;
#[cfg(test)]
mod tests_edge;
#[cfg(test)]
mod tests_explore;
#[cfg(test)]
mod tests_features;
#[cfg(test)]
mod tests_films;
#[cfg(test)]
mod tests_fit;
#[cfg(test)]
mod tests_gaps;
#[cfg(test)]
mod tests_golden;
#[cfg(test)]
mod tests_grid;
#[cfg(test)]
mod tests_habits;
#[cfg(test)]
mod tests_layout;
#[cfg(test)]
mod tests_leaving;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests_pinned;
#[cfg(test)]
mod tests_screens;
#[cfg(test)]
mod tests_scripts;
#[cfg(test)]
mod tests_scroll;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_select;
#[cfg(test)]
mod tests_selecting;
#[cfg(test)]
mod tests_session;
#[cfg(test)]
mod tests_show;
#[cfg(test)]
mod tests_side_menu;
#[cfg(test)]
mod tests_split;
#[cfg(test)]
mod tests_starred;
#[cfg(test)]
mod tests_trash;
#[cfg(test)]
mod tests_trash_failed;
#[cfg(test)]
mod tests_udisks;
#[cfg(test)]
mod tests_udisks_crypt;
#[cfg(test)]
mod tests_undo;
#[cfg(test)]
mod tests_watch;
#[cfg(test)]
mod tests_zoom_strip;

#[cfg(test)]
mod perf;
#[cfg(test)]
mod perf_scenarios;

use std::process::ExitCode;

use tracing::info;

#[expect(clippy::print_stderr, reason = "a fatal error has to reach the terminal")]
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), cli::AppError> {
    if mock::requested() {
        mock::enter()?;
    }
    logging::init();
    let _panic_guard = logging::install_panic_hook();
    info!(
        version = env!("CARGO_PKG_VERSION"),
        pid = std::process::id(),
        "mykrut starting"
    );
    let result = cli::run();
    mock::cleanup();
    result
}
