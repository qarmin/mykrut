//! The line under an item's name in the grid view (Nautilus' "Icon view captions", Nemo's "Icon captions").

use crate::{columns::Column, i18n::tr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridCaption {
    #[default]
    Nothing,
    Size,
    Modified,
    Kind,
    Created,
    Accessed,
    Permissions,
    Owner,
    Group,
}

impl GridCaption {
    /// In the order offered; the settings file keeps the index, so new captions go at the end.
    pub const ALL: [Self; 9] = [
        Self::Nothing,
        Self::Size,
        Self::Modified,
        Self::Kind,
        Self::Created,
        Self::Accessed,
        Self::Permissions,
        Self::Owner,
        Self::Group,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => tr("Nothing"),
            Self::Size => tr("Size"),
            Self::Modified => tr("Modified"),
            Self::Kind => tr("Type"),
            Self::Created => tr("Created"),
            Self::Accessed => tr("Accessed"),
            Self::Permissions => tr("Permissions"),
            Self::Owner => tr("Owner"),
            Self::Group => tr("Group"),
        }
    }

    /// The list column whose text the caption shows.
    pub fn column(self) -> Option<Column> {
        match self {
            Self::Nothing => None,
            Self::Size => Some(Column::Size),
            Self::Modified => Some(Column::Modified),
            Self::Kind => Some(Column::Kind),
            Self::Created => Some(Column::Created),
            Self::Accessed => Some(Column::Accessed),
            Self::Permissions => Some(Column::Permissions),
            Self::Owner => Some(Column::Owner),
            Self::Group => Some(Column::Group),
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|c| *c == self).map_or(0, |i| i as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::GridCaption;

    #[test]
    fn the_index_round_trips_and_unknown_indexes_show_nothing() {
        for caption in GridCaption::ALL {
            assert_eq!(GridCaption::from_index(caption.index()), caption);
        }
        assert_eq!(GridCaption::from_index(200), GridCaption::Nothing);
    }
}
