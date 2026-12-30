use zelazo::app::{WindowFrame, WindowRequest};

use crate::tests::{fixture, harness};

const OWN_FRAME: WindowFrame = WindowFrame {
    own_decorations: true,
    maximized: false,
};

#[test]
fn the_title_bar_drawn_by_mykrut_shows_the_folder_and_asks_the_window_manager() {
    let dir = fixture("own-frame");
    let mut h = harness(&dir);
    assert!(
        h.rect("window-frame-close").is_err(),
        "no frame where the desktop draws one"
    );

    h.set_window_frame(OWN_FRAME);
    h.settle();
    assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
    let title = h.app().window_title.clone();
    assert!(!title.is_empty());
    assert_eq!(h.text("window-frame-title-text"), Some(title));

    h.click("window-frame-maximize").unwrap();
    h.click("window-frame-minimize").unwrap();
    h.settle();
    assert_eq!(
        h.take_window_requests(),
        vec![WindowRequest::ToggleMaximize, WindowRequest::Minimize]
    );
    assert!(!h.take_quit());

    h.click("window-frame-close").unwrap();
    h.settle();
    assert!(h.take_quit());
}
