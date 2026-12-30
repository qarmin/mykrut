//! The permission checkboxes of the Properties dialog, for one item or several at once.

use std::path::{Path, PathBuf};

use crate::chmod_tree::Outcome;

/// Read, write and execute of owner, group and others: the bits that have checkboxes.
const RWX_BITS: u32 = 0o777;
/// With setuid, setgid and sticky, which have no checkbox and are kept as they are.
const ALL_BITS: u32 = 0o7777;

pub struct ChmodEdit {
    /// Each item with its permission bits when the dialog opened.
    items: Vec<(PathBuf, u32)>,
    /// Bits set on every item, then changed by the checkboxes.
    mode: u32,
    /// Bits the user toggled; the others keep each item's own value.
    touched: u32,
}

impl ChmodEdit {
    pub fn new(items: Vec<(PathBuf, u32)>) -> Option<Self> {
        let items: Vec<(PathBuf, u32)> = items.into_iter().map(|(p, m)| (p, m & ALL_BITS)).collect();
        let mode = items.iter().map(|(_, m)| *m).reduce(|a, b| a & b)?;
        Some(Self {
            items,
            mode,
            touched: 0,
        })
    }

    pub fn mode(&self) -> u32 {
        self.mode
    }

    /// The only item, when there is exactly one.
    pub fn single(&self) -> Option<&Path> {
        match self.items.as_slice() {
            [(path, _)] => Some(path),
            _ => None,
        }
    }

    /// Checkbox bits that differ between the items and were not toggled yet.
    pub fn mixed(&self) -> u32 {
        let any = self.items.iter().fold(0, |acc, (_, m)| acc | m);
        (any & !self.mode) & !self.touched & RWX_BITS
    }

    pub fn set(&mut self, bit: u32, on: bool) {
        self.touched |= bit;
        self.mode = if on { self.mode | bit } else { self.mode & !bit };
    }

    fn wanted(&self, current: u32) -> u32 {
        (current & !self.touched) | (self.mode & self.touched)
    }

    /// Whether applying would change any item.
    pub fn changes(&self) -> bool {
        self.items.iter().any(|(_, m)| self.wanted(*m) != *m)
    }

    /// Every item with the bits it gets.
    pub fn plan(&self) -> Vec<(PathBuf, u32)> {
        self.items.iter().map(|(p, m)| (p.clone(), self.wanted(*m))).collect()
    }
}

pub fn apply(plan: &[(PathBuf, u32)]) -> Outcome {
    let mut outcome = Outcome::default();
    for (path, mode) in plan {
        match mykrut_core::set_permissions(path, *mode) {
            Ok(()) => outcome.changed += 1,
            Err(e) => outcome.fail(path.clone(), crate::errors::file_op(&e)),
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(modes: &[u32]) -> ChmodEdit {
        ChmodEdit::new(
            modes
                .iter()
                .enumerate()
                .map(|(i, m)| (PathBuf::from(format!("/f{i}")), *m))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn untouched_bits_keep_each_item_s_own_value() {
        let mut e = edit(&[0o644, 0o755]);
        assert_eq!(e.mode(), 0o644);
        assert_eq!(e.mixed(), 0o111);
        e.set(0o020, true);
        assert_eq!(e.mixed(), 0o111);
        let modes: Vec<u32> = e.plan().into_iter().map(|(_, m)| m).collect();
        assert_eq!(modes, [0o664, 0o775]);
        e.set(0o001, false);
        assert_eq!(e.mixed(), 0o110);
        let modes: Vec<u32> = e.plan().into_iter().map(|(_, m)| m).collect();
        assert_eq!(modes, [0o664, 0o774]);
    }

    #[test]
    fn special_bits_survive_and_an_empty_list_has_no_editor() {
        let mut e = edit(&[0o4755]);
        assert!(!e.changes());
        e.set(0o002, true);
        assert!(e.changes());
        assert_eq!(e.plan().first().map(|(_, m)| *m), Some(0o4757));
        assert!(ChmodEdit::new(Vec::new()).is_none());
    }
}
