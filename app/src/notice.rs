//! A desktop notification when a long operation ends while the window is in the background, as Nautilus and Nemo do.

use mykrut_core::Op;
use zelazo::app::Task;

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
};

/// What the notification sent while the window was in the background said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// The operations that tell the desktop when they end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Transfer(Op),
    Delete,
}

impl Ended {
    fn title(self, complete: bool) -> &'static str {
        match (self, complete) {
            (Self::Transfer(Op::Copy), true) => tr("Copying finished"),
            (Self::Transfer(Op::Move), true) => tr("Moving finished"),
            (Self::Delete, true) => tr("Deleting finished"),
            (Self::Transfer(Op::Copy), false) => tr("Copying stopped"),
            (Self::Transfer(Op::Move), false) => tr("Moving stopped"),
            (Self::Delete, false) => tr("Deleting stopped"),
        }
    }
}

impl FileManager {
    pub(crate) fn window_focus(&mut self, focused: bool) {
        self.window_focused = focused;
        if focused {
            self.last_notice = None;
        }
    }

    /// Tells the desktop that `ended` is over unless the window has the focus (the status bar says it then); `complete`
    /// is false when it was cancelled or something failed.
    pub(crate) fn notify_ended(&mut self, ended: Ended, complete: bool, body: String) -> Task<Msg> {
        if self.window_focused {
            return Task::none();
        }
        let notice = Notice {
            title: ended.title(complete).to_owned(),
            body,
        };
        let task = if crate::mock::is_mock() {
            Task::none()
        } else {
            Task::notify(notice.title.clone(), notice.body.clone())
        };
        self.last_notice = Some(notice);
        task
    }
}
