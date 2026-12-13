use std::{
    sync::{Arc, Mutex, PoisonError},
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
        if let Some(size) = cx.size("root") {
            let seen = (size.width.round() as u32, size.height.round() as u32);
            *self.window_seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen);
        }
    }

    pub(crate) fn window_tick(&mut self) -> Task<Msg> {
        let seen = *self.window_seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(size) = seen.filter(|s| s.0 >= MIN.0 && s.1 >= MIN.1)
            && size != self.saved_window
        {
            self.saved_window = size;
            let mut settings = crate::settings::load();
            settings.window_size = size;
            if let Err(e) = crate::settings::save(&settings) {
                tracing::warn!(error = %e, "could not save the window size");
            }
        }
        Task::timer("window-size", TICK, Msg::WindowSizeTick)
    }
}
