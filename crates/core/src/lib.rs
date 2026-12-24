//! Core types and filesystem operations for the file manager.
//!
//! No UI dependencies - this crate is pure logic, async I/O, and data model.

pub mod bulk_apply;
pub mod bulk_rename;
pub mod checksum;
pub mod completion;
pub mod copy_progress;
pub mod deep_count;
pub mod delete_progress;
pub mod disk_space;
pub mod exec_line;
pub mod file_ops;
pub mod icon_map;
pub mod icon_theme;
pub mod local_fs;
pub mod media_meta;
pub mod mime_db;
pub mod mime_tree;
pub mod mounts;
pub mod no_replace;
pub mod pattern;
pub mod rate;
pub mod recent;
pub mod scripts;
pub mod search_filter;
pub mod templates;
pub mod theme_names;
pub mod thumbnails;
pub mod trash_cans;
pub mod trash_io;
pub mod types;
pub mod uid_map;
pub mod uri;
pub mod user_actions;

#[cfg(test)]
mod test_support;

pub use copy_progress::{
    CancelFlag, Conflict, CopyError, CopyOutcome, Op, PauseFlag, Progress, prescan, run as run_copy,
    run_named as run_copy_named, run_with as run_copy_with,
};
pub use deep_count::{DeepCountStats, deep_count};
pub use delete_progress::{DeleteOutcome, DeleteProgress, delete_with_progress};
pub use file_ops::{
    FileOpError, create_directory, delete_permanently, move_to_trash, rename_in_place, set_permissions, trash_each,
    unique_destination, unique_folder_destination, validate_name,
};
pub use icon_map::{icon_for_entry, icon_for_mime, icon_for_xdg_user_dir};
pub use local_fs::LocalFs;
pub use media_meta::{MediaInfo, MediaKind, probe as probe_media};
pub use no_replace::rename_no_replace;
pub use pattern::NamePattern;
pub use rate::RateMeter;
pub use thumbnails::{ThumbSize, display_thumbnail, generate_image as generate_thumbnail, generate_or_fail};
pub use types::{FileEntry, FileType, Location, Permissions};
pub use uri::file_uri;
