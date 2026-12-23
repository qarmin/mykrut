//! Screens of the quick preview (Space).

use std::path::Path;

use zelazo::test::Harness;

use crate::{
    model::{FileManager, Msg},
    screens::{Screen, WAIT, go, select},
};

pub mod id {
    pub const PREVIEW_ARCHIVE: &str = "preview-archive";
    pub const PREVIEW_TEXT: &str = "preview-text";
    pub const PREVIEW_FACTS: &str = "preview-facts";
}

fn preview(h: &mut Harness<FileManager>, folder: &Path, name: &str) {
    go(h, folder);
    select(h, &[name]);
    h.send(Msg::TogglePreview);
    h.wait_until(WAIT, |a| a.preview.as_ref().is_some_and(|p| p.body.is_some()));
}

pub const QUICK_SCREENS: &[Screen] = &[
    Screen {
        id: id::PREVIEW_ARCHIVE,
        about: "the quick preview of an archive: what it holds",
        build: |h, home| preview(h, &home.join("Downloads"), "sample.tar"),
    },
    Screen {
        id: id::PREVIEW_TEXT,
        about: "the quick preview of a text file",
        build: |h, home| preview(h, &home.join("Documents"), "main.rs"),
    },
    Screen {
        id: id::PREVIEW_FACTS,
        about: "the quick preview of a file with no picture and no text",
        build: |h, home| preview(h, &home.join("Downloads"), "big.iso"),
    },
];
