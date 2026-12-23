//! The optional columns of the list view beside the always shown Name.

use mykrut_core::{FileEntry, FileType, uid_map};
use zelazo::{
    app::{Space, ViewCx},
    widgets::MenuItem,
};

use crate::{
    i18n::trf,
    listing::SortKey,
    menu::Action,
    model::{FileManager, MAX_COLUMN, MIN_COLUMN, MenuState},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Size,
    Modified,
    Kind,
    Permissions,
    Owner,
    Group,
    Starred,
    Created,
    Accessed,
}

pub const COUNT: usize = 9;
/// What a name keeps of the row before columns give way to it.
const NAME_ROOM: f32 = 140.0;
/// The narrowest a column gets for want of room, as a part of its own width.
const LEAST_SHARE: f32 = 0.6;

impl Column {
    /// In the order they are offered, and drawn until headers are dragged (`column_order.rs`).
    pub const ALL: [Self; COUNT] = [
        Self::Size,
        Self::Modified,
        Self::Created,
        Self::Accessed,
        Self::Kind,
        Self::Permissions,
        Self::Owner,
        Self::Group,
        Self::Starred,
    ];
    /// In [`Self::index`] order, the order of the visibility and width arrays and of the settings file.
    pub const BY_INDEX: [Self; COUNT] = [
        Self::Size,
        Self::Modified,
        Self::Kind,
        Self::Permissions,
        Self::Owner,
        Self::Group,
        Self::Starred,
        Self::Created,
        Self::Accessed,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Size => 0,
            Self::Modified => 1,
            Self::Kind => 2,
            Self::Permissions => 3,
            Self::Owner => 4,
            Self::Group => 5,
            Self::Starred => 6,
            Self::Created => 7,
            Self::Accessed => 8,
        }
    }

    /// What a click on the header sorts by.
    pub fn sort_key(self) -> SortKey {
        match self {
            Self::Size => SortKey::Size,
            Self::Modified => SortKey::Modified,
            Self::Kind => SortKey::Kind,
            Self::Permissions => SortKey::Permissions,
            Self::Owner => SortKey::Owner,
            Self::Group => SortKey::Group,
            Self::Starred => SortKey::Starred,
            Self::Created => SortKey::Created,
            Self::Accessed => SortKey::Accessed,
        }
    }

    pub fn label(self) -> &'static str {
        self.sort_key().label()
    }

    /// Suffix of the cell keys (`t0-row-3-size`) and of the settings checkbox keys (`set-col-size`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Modified => "modified",
            Self::Kind => "kind",
            Self::Permissions => "permissions",
            Self::Owner => "owner",
            Self::Group => "group",
            Self::Starred => "starred",
            Self::Created => "created",
            Self::Accessed => "accessed",
        }
    }

    pub fn default_width(self) -> f32 {
        match self {
            Self::Size | Self::Owner | Self::Group => 90.0,
            Self::Modified | Self::Created | Self::Accessed => 150.0,
            Self::Kind => 140.0,
            Self::Permissions => 110.0,
            Self::Starred => 40.0,
        }
    }

    /// The star column is narrower by default than any other may get.
    pub fn clamp_width(self, width: f32) -> f32 {
        width.clamp(MIN_COLUMN.min(self.default_width()), MAX_COLUMN)
    }

    /// A split pane is too narrow for more than the size and the date beside the name.
    pub fn fits_split(self) -> bool {
        matches!(self, Self::Size | Self::Modified)
    }

    fn menu_item(self, shown: bool) -> MenuItem {
        let args = [("column", self.label())];
        MenuItem::new(if shown {
            trf("Hide {column} column", &args)
        } else {
            trf("Show {column} column", &args)
        })
    }
}

/// `drwxr-xr-x` like `ls -l` and Nautilus: the type letter, then read, write and execute for owner, group and others.
pub fn permissions_text(entry: &FileEntry) -> String {
    let kind = match (entry.is_symlink, entry.file_type) {
        (true, _) => 'l',
        (false, FileType::Directory) => 'd',
        (false, FileType::Special) => 's',
        (false, FileType::Regular | FileType::Symlink) => '-',
    };
    let mode = entry.permissions.mode;
    let bit = |mask: u32, c: char| if mode & mask != 0 { c } else { '-' };
    [
        kind,
        bit(0o400, 'r'),
        bit(0o200, 'w'),
        bit(0o100, 'x'),
        bit(0o040, 'r'),
        bit(0o020, 'w'),
        bit(0o010, 'x'),
        bit(0o004, 'r'),
        bit(0o002, 'w'),
        bit(0o001, 'x'),
    ]
    .iter()
    .collect()
}

pub fn owner_text(entry: &FileEntry) -> String {
    let uid = entry.permissions.uid;
    uid_map::user_name(uid).unwrap_or_else(|| uid.to_string())
}

pub fn group_text(entry: &FileEntry) -> String {
    let gid = entry.permissions.gid;
    uid_map::group_name(gid).unwrap_or_else(|| gid.to_string())
}

pub fn shown_in(settings: &crate::settings::PersistedSettings) -> [bool; COUNT] {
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
    ]
}

pub fn widths_in(settings: &crate::settings::PersistedSettings) -> [f32; COUNT] {
    Column::BY_INDEX.map(|column| {
        settings
            .col_widths
            .get(column.index())
            .map_or_else(|| column.default_width(), |w| column.clamp_width(*w))
    })
}

/// The label of a column entry in the header menu.
pub fn menu_item(column: Column, shown: [bool; COUNT]) -> MenuItem {
    column.menu_item(shown.get(column.index()).copied().unwrap_or(false))
}

impl FileManager {
    pub(crate) fn column_shown(&self, column: Column) -> bool {
        self.columns.get(column.index()).copied().unwrap_or(false)
    }

    pub(crate) fn column_width(&self, column: Column) -> f32 {
        self.col_widths
            .get(column.index())
            .copied()
            .unwrap_or_else(|| column.default_width())
    }

    /// The columns drawn now, in order.
    pub(crate) fn visible_columns(&self) -> Vec<Column> {
        self.column_order
            .into_iter()
            .filter(|c| self.column_shown(*c) && (self.split.is_none() || c.fits_split()))
            .collect()
    }

    /// The columns of pane `ti` with the widths they are drawn at. Beside a readable name they get narrower in a narrow
    /// pane, and the last ones are left out whole once that is not enough, instead of being cut at the edge.
    pub(crate) fn drawn_columns(&self, cx: &ViewCx, ti: usize) -> Vec<(Column, f32)> {
        let zoom = self.list_zoom();
        let mut columns: Vec<(Column, f32)> = self
            .visible_columns()
            .into_iter()
            .map(|column| (column, self.column_width(column) * zoom))
            .collect();
        let pane = Self::pane_width(cx, ti);
        if pane <= 0.0 {
            return columns;
        }
        let gap = cx.space(Space::Xs);
        let location = self.shown_location_width(ti).map_or(0.0, |width| width + gap);
        let room = pane - 2.0 * cx.space(Space::Sm) - NAME_ROOM * zoom - location;
        let share = loop {
            let wanted: f32 = columns.iter().map(|(_, width)| width).sum();
            let share = (room - columns.len() as f32 * gap) / wanted;
            if columns.is_empty() || share >= LEAST_SHARE {
                break share.min(1.0);
            }
            columns.pop();
        };
        for (_, width) in &mut columns {
            *width = (*width * share).floor();
        }
        columns
    }

    /// Right click on the list header: show or hide each column, or go back to the default ones.
    pub(crate) fn open_header_menu(&mut self, x: f32, y: f32) {
        self.menu = Some(MenuState {
            at: (x, y),
            actions: Column::ALL
                .map(Action::ToggleColumn)
                .into_iter()
                .chain([Action::DefaultColumns])
                .collect(),
            ..MenuState::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::SystemTime};

    use mykrut_core::Permissions;

    use super::*;

    #[test]
    fn permissions_read_like_ls() {
        let entry = FileEntry {
            path: PathBuf::from("a"),
            display_name: "a".to_owned(),
            file_type: FileType::Directory,
            mime: None,
            size: 0,
            mtime: SystemTime::UNIX_EPOCH,
            created: None,
            accessed: SystemTime::UNIX_EPOCH,
            permissions: Permissions {
                mode: 0o40750,
                ..Permissions::default()
            },
            is_hidden: false,
            is_symlink: false,
        };
        assert_eq!(permissions_text(&entry), "drwxr-x---");
        let file = FileEntry {
            file_type: FileType::Regular,
            permissions: Permissions {
                mode: 0o100644,
                ..Permissions::default()
            },
            ..entry
        };
        assert_eq!(permissions_text(&file), "-rw-r--r--");
    }

    #[test]
    fn widths_saved_before_the_owner_columns_keep_and_the_new_ones_get_defaults() {
        let settings = crate::settings::PersistedSettings {
            col_widths: vec![100.0, 9999.0, 140.0],
            ..crate::settings::PersistedSettings::default()
        };
        let widths = widths_in(&settings);
        assert_eq!(widths.get(..2), Some([100.0, MAX_COLUMN].as_slice()));
        assert_eq!(widths.get(Column::Owner.index()), Some(&Column::Owner.default_width()));
    }

    #[test]
    fn every_column_has_its_own_index() {
        for (i, column) in Column::BY_INDEX.into_iter().enumerate() {
            assert_eq!(column.index(), i);
        }
        let mut drawn = Column::ALL.map(Column::index);
        drawn.sort_unstable();
        assert_eq!(drawn, std::array::from_fn(|i| i));
    }
}
