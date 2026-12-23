//! Screens of the registry in `screens.rs` about the status pages of a pane without rows (`placeholder.rs`).

use zelazo::test::Harness;

use crate::{
    model::{FileManager, Msg},
    screens::{Screen, WAIT, go},
};

pub mod id {
    pub const EMPTY_HIDDEN: &str = "empty-hidden";
    pub const SEARCH_PROMPT: &str = "search-prompt";
    pub const SEARCH_NONE: &str = "search-none";
    pub const STARRED_NONE: &str = "starred-none";
    pub const TRASH_FAILED: &str = "trash-failed";
}

/// A query no file of the fixture matches.
pub(crate) const NO_MATCH_QUERY: &str = "zzqx";
/// A folder of the fixture holding only hidden files, made by the `empty-hidden` screen.
pub(crate) const HIDDEN_ONLY: &str = "Hidden only";

fn search_done(h: &mut Harness<FileManager>) {
    h.wait_until(WAIT, |a| a.tab().search.as_ref().is_some_and(|s| !s.searching));
}

pub const EMPTY_SCREENS: &[Screen] = &[
    Screen {
        id: id::EMPTY_HIDDEN,
        about: "a folder holding only two hidden files: the status page offers to show them",
        build: |h, home| {
            let dir = home.join(HIDDEN_ONLY);
            for name in [".cache", ".hidden-notes"] {
                if let Err(e) = std::fs::create_dir_all(dir.join(name)) {
                    tracing::warn!(error = %e, "cannot make the hidden-only folder");
                }
            }
            go(h, &dir);
        },
    },
    Screen {
        id: id::SEARCH_PROMPT,
        about: "the search bar just opened, nothing typed: the pane says where it searches",
        build: |h, home| {
            go(h, &home.join("Documents"));
            h.send(Msg::SearchOpen);
        },
    },
    Screen {
        id: id::SEARCH_NONE,
        about: "a search that found nothing, with a button to search file contents too",
        build: |h, home| {
            go(h, &home.join("Documents"));
            h.send(Msg::SearchOpen);
            h.send(Msg::SearchEdited(NO_MATCH_QUERY.to_owned()));
            search_done(h);
        },
    },
    Screen {
        id: id::STARRED_NONE,
        about: "the Starred place with nothing starred",
        build: |h, _| {
            h.send(Msg::ShowStarred);
            search_done(h);
        },
    },
    Screen {
        id: id::TRASH_FAILED,
        about: "the question whether to delete for good what the trash had no room for",
        build: |h, home| {
            let documents = home.join("Documents");
            go(h, &documents);
            h.send(Msg::TrashFailed(crate::trash_failed::TrashFailure {
                left: vec![documents.join("notes.txt")],
                trashed: Vec::new(),
                why: crate::i18n::tr("There is no space left on the disk").to_owned(),
            }));
        },
    },
];
