//! A window nobody touches costs nothing: the timers run without building the view again.

use std::{sync::PoisonError, time::Duration};

use mykrut_core::disk_space::DiskSpace;

use crate::{
    model::Msg,
    tests::{fixture, harness_with},
    usage_bar::shows_the_same,
};

/// Several periods of the slowest timer.
const IDLE: Duration = Duration::from_secs(20);

#[test]
fn an_idle_window_does_not_build_its_view() {
    let dir = fixture("idle");
    let mut seen = None;
    let mut h = harness_with(&dir, |app| seen = Some(app.window_seen.clone()));
    let seen = seen.unwrap();
    h.send(Msg::WindowSizeTick);
    h.settle();
    h.frame().unwrap();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    // as in a window, without the build that only checks `Task::keep_view`
    h.runtime_mut().check_kept_views(false);
    let updates = h.runtime_mut().updates();
    // every build of the view writes the size it saw
    *seen.lock().unwrap_or_else(PoisonError::into_inner) = None;
    h.advance(IDLE.as_millis() as u64);
    assert!(h.runtime_mut().updates() > updates, "the timer ran");
    assert_eq!(*seen.lock().unwrap_or_else(PoisonError::into_inner), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_few_bytes_written_elsewhere_do_not_change_the_usage_of_a_disk() {
    let disk = |free| Some(DiskSpace { free, total: 1 << 40 });
    assert!(shows_the_same(disk(500 << 30), disk((500 << 30) - 4096)));
    assert!(!shows_the_same(disk(500 << 30), disk(400 << 30)));
    assert!(!shows_the_same(disk(500 << 30), None));
}
