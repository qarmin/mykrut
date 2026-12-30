use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use mykrut_core::disk_space::DiskSpace;
use zelazo::app::{Task, ViewCx, WindowPlacement};

use crate::{
    model::{FileManager, Msg},
    settings::PersistedSettings,
};

const TICK: Duration = Duration::from_secs(2);
const MIN: (u32, u32) = (400, 300);

/// The window size the last view saw, for the drags that leave the window.
pub type Seen = Arc<Mutex<Option<(u32, u32)>>>;

fn save(settings: &PersistedSettings) {
    if let Err(e) = crate::settings::save(settings) {
        tracing::warn!(error = %e, "could not save the state of the window");
    }
}

impl FileManager {
    pub(crate) fn note_window_size(&self, cx: &ViewCx) {
        let (width, height) = cx.window_size();
        if width > 0.0 && height > 0.0 {
            let seen = (width.round() as u32, height.round() as u32);
            *self.window_seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen);
        }
    }

    /// The last word of a closing window: the next one opens where it was, with the same tabs if the user wants that.
    pub(crate) fn save_window(&mut self, placement: Option<WindowPlacement>) {
        let mut settings = crate::settings::load();
        self.save_session(&mut settings);
        if let Some(placement) = placement {
            settings.window_maximized = placement.maximized;
            settings.window_position = placement.position;
            if placement.width >= MIN.0 && placement.height >= MIN.1 {
                settings.window_size = (placement.width, placement.height);
            }
        }
        save(&settings);
        crate::write_later::flush();
    }

    pub(crate) fn window_tick(&mut self) -> Task<Msg> {
        if self.wanted_session() != self.saved_session {
            let mut settings = crate::settings::load();
            self.save_session(&mut settings);
            save(&settings);
        }
        let next = Task::timer("window", TICK, Msg::WindowTick);
        if let Some(text) = crate::shared_files::broken_files_text() {
            self.error = Some(text);
            return next;
        }
        if let Some(task) = self.reread_shared() {
            return Task::batch([next, task]);
        }
        Task::batch([next, self.look_at_disk(), Task::keep_view()])
    }

    /// Asks a worker whether the trash holds something and how full the disk is; one at a time, a disk may hang.
    pub(crate) fn look_at_disk(&mut self) -> Task<Msg> {
        if std::mem::replace(&mut self.disk_asked, true) {
            return Task::none();
        }
        Task::run(|| Msg::DiskSeen {
            trash_full: crate::places::trash_has_items(),
            root_space: crate::places::root_space(),
        })
    }

    pub(crate) fn disk_seen(&mut self, trash_full: bool, root_space: Option<DiskSpace>) -> Task<Msg> {
        self.disk_asked = false;
        if trash_full == self.trash_full && crate::usage_bar::shows_the_same(root_space, self.root_space) {
            return Task::keep_view();
        }
        (self.trash_full, self.root_space) = (trash_full, root_space);
        Task::none()
    }
}
