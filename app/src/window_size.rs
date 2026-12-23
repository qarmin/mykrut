use std::{
    sync::{Arc, Mutex, PoisonError, atomic::Ordering},
    time::Duration,
};

use zelazo::app::{Task, ViewCx};

use crate::model::{FileManager, Msg};

const TICK: Duration = Duration::from_secs(2);
const MIN: (u32, u32) = (400, 300);

/// The window size the last view saw; views cannot send messages, so a timer reads it and saves it when it changed.
pub type Seen = Arc<Mutex<Option<(u32, u32)>>>;

impl FileManager {
    pub(crate) fn note_window_size(&self, cx: &ViewCx) {
        let (width, height) = cx.window_size();
        if width > 0.0 && height > 0.0 {
            let seen = (width.round() as u32, height.round() as u32);
            *self.window_seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen);
        }
    }

    pub(crate) fn window_tick(&mut self) -> Task<Msg> {
        let seen = *self.window_seen.lock().unwrap_or_else(PoisonError::into_inner);
        let maximized = self.window_maximized.load(Ordering::Relaxed);
        // A maximized window is as big as the screen: the size to come back to is the one before.
        let size = seen
            .filter(|s| s.0 >= MIN.0 && s.1 >= MIN.1 && !maximized)
            .filter(|size| *size != self.saved_window);
        let session_changed = self.wanted_session() != self.saved_session;
        if size.is_some() || maximized != self.saved_maximized || session_changed {
            let mut settings = crate::settings::load();
            self.save_session(&mut settings);
            if let Some(size) = size {
                self.saved_window = size;
                settings.window_size = size;
            }
            self.saved_maximized = maximized;
            settings.window_maximized = maximized;
            if let Err(e) = crate::settings::save(&settings) {
                tracing::warn!(error = %e, "could not save the window size");
            }
        }
        let next = Task::timer("window-size", TICK, Msg::WindowSizeTick);
        let (trash_full, root_space) = (crate::places::trash_has_items(), crate::places::root_space());
        if trash_full == self.trash_full && crate::usage_bar::shows_the_same(root_space, self.root_space) {
            return Task::batch([next, Task::keep_view()]);
        }
        (self.trash_full, self.root_space) = (trash_full, root_space);
        next
    }
}
