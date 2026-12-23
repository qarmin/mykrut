//! Where every folder of a tab was scrolled to.
//!
//! zelazo keeps an offset by the key of the list, which stands for a place in the window: another folder or another tab
//! shown there would take it over, and it is forgotten while the list is not shown.

use std::{cell::Cell, collections::HashMap, path::PathBuf};

use zelazo::app::ViewCx;

use crate::{
    model::FileManager,
    scroll_goal::ScrollGoal,
    tab::{Opening, Tab, ViewMode},
};

/// The part of a scroll request that counts the requests of one tab; the id of the tab stands above it.
const REVEAL_BITS: u32 = 32;

#[derive(Default)]
pub struct ScrollMemory {
    /// Where the list is now, as the last view of it saw.
    seen: Cell<f64>,
    /// Where the list is to start; the window still shows the offset of what was there before.
    start: Cell<Option<f64>>,
    /// The folder was come back to: its old place counts for more than showing the item selected in it.
    returned: bool,
    /// Where the folders this tab left were scrolled to, in the view they had.
    left: HashMap<PathBuf, (ViewMode, f64)>,
}

impl ScrollMemory {
    pub fn waiting(&self) -> Option<f64> {
        self.start.get()
    }
}

impl Tab {
    /// Differs from the request of any other tab, so a list that gets another tab goes to the place of that tab.
    pub fn scroll_request(&self) -> u64 {
        (self.id << REVEAL_BITS) | (self.reveal & u64::from(u32::MAX))
    }

    /// The offset a goal starts from: that of the list, or the one it has not been brought to yet.
    pub(crate) fn scroll_from(&self, cx: &ViewCx, key: &str) -> f64 {
        let scroll = cx.scroll(key).y;
        let memory = &self.scroll_memory;
        if cx.is_new_scroll_request(key, self.scroll_request()) {
            return memory.start.get().unwrap_or(scroll);
        }
        // the head of a big folder may be too short for the offset: it is asked for again with the whole listing
        if !self.loading {
            memory.start.set(None);
        }
        memory.seen.set(scroll);
        scroll
    }

    pub(crate) fn open_at(&mut self, offset: f64) {
        self.scroll_memory.start.set(Some(offset));
        self.scroll_goal = ScrollGoal::Offset(offset);
        self.reveal += 1;
    }

    pub(crate) fn remember_scroll(&mut self) {
        if self.search.is_none() {
            let offset = self.scroll_memory.seen.get();
            self.scroll_memory
                .left
                .insert(self.current.clone(), (self.mode, offset));
        }
    }

    /// Goes to where the folder was scrolled to when this tab left it.
    pub(crate) fn open_where_left(&mut self) {
        let left = self.scroll_memory.left.get(&self.current);
        self.scroll_memory.returned = left.is_some();
        let offset = left
            .filter(|(mode, _)| *mode == self.mode)
            .map_or(0.0, |&(_, offset)| offset);
        self.open_at(offset);
    }

    /// The listing is complete: its head may have been too short to be scrolled far enough.
    pub(crate) fn resume_scroll(&mut self) {
        let returned = std::mem::take(&mut self.scroll_memory.returned);
        let shows_an_item = matches!(self.scroll_goal, ScrollGoal::Cursor);
        if let Some(offset) = self.scroll_memory.start.get()
            && (returned || !shows_an_item)
        {
            self.open_at(offset);
        }
    }
}

impl FileManager {
    /// Gives the tabs that just opened a folder the view and the order of that folder. Only then: a reload or a choice
    /// made elsewhere never changes what is on the screen.
    pub(crate) fn settle_opened(&mut self) {
        if self.tabs.iter().all(|tab| tab.opening.is_none()) {
            return;
        }
        self.sync_watch();
        for tab in &mut self.tabs {
            let Some(opening) = tab.opening.take() else {
                continue;
            };
            tab.mode = self
                .folder_views
                .get(&tab.current)
                .copied()
                .unwrap_or(self.default_view);
            tab.sort = self
                .folder_sorts
                .get(&tab.current)
                .copied()
                .unwrap_or(self.default_sort);
            match opening {
                Opening::Anew => tab.open_at(0.0),
                Opening::Return => tab.open_where_left(),
            }
        }
    }

    /// The tabs on the screen, by their place in the strip, id and view.
    pub(crate) fn tabs_on_screen(&self) -> [Option<(usize, u64, ViewMode)>; 2] {
        let [first, second] = self.split.map_or([Some(self.active), None], |pair| pair.map(Some));
        [first, second].map(|index| {
            let index = index?;
            let tab = self.tabs.get(index)?;
            Some((index, tab.id, tab.mode))
        })
    }

    /// A tab that came to the screen, or to another place on it, is where it was when it was seen last.
    pub(crate) fn keep_scroll_of_shown(&mut self, before: [Option<(usize, u64, ViewMode)>; 2]) {
        for (index, id, mode) in self.tabs_on_screen().into_iter().flatten() {
            if before.contains(&Some((index, id, mode))) {
                continue;
            }
            let Some(tab) = self.tabs.get_mut(index) else {
                continue;
            };
            if tab.scroll_memory.waiting().is_some() {
                continue;
            }
            if before
                .iter()
                .flatten()
                .any(|&(_, other, old)| other == id && old != mode)
            {
                // an offset means nothing in another view, the current item does
                tab.open_at(0.0);
                tab.show_cursor();
            } else {
                tab.open_at(tab.scroll_memory.seen.get());
            }
        }
    }
}
