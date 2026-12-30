//! The largest file that gets a thumbnail, like "Only for files smaller than" in Nemo and Nautilus.

use mykrut_core::FileEntry;

use crate::i18n::tr;

const MB: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbLimit {
    #[default]
    Unlimited,
    Mb10,
    Mb100,
    Gb1,
}

impl ThumbLimit {
    pub const ALL: [Self; 4] = [Self::Unlimited, Self::Mb10, Self::Mb100, Self::Gb1];

    const fn max_bytes(self) -> Option<u64> {
        match self {
            Self::Unlimited => None,
            Self::Mb10 => Some(10 * MB),
            Self::Mb100 => Some(100 * MB),
            Self::Gb1 => Some(1000 * MB),
        }
    }

    pub fn allows(self, entry: &FileEntry) -> bool {
        self.max_bytes().is_none_or(|max| entry.size <= max)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unlimited => tr("Any size"),
            Self::Mb10 => "10 MB",
            Self::Mb100 => "100 MB",
            Self::Gb1 => "1 GB",
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|l| *l == self).map_or(0, |i| i as u8)
    }
}
