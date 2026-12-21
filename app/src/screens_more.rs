//! More screens of the registry in `screens.rs`: the folder chooser and drag and drop states.

use mykrut_core::Op;
use zelazo::test::Selector;

use crate::{
    folder_pick::PickMsg,
    model::Msg,
    screens::{Screen, WAIT, id, with_selection},
};

pub const MORE: &[Screen] = &[
    Screen {
        id: id::COPY_TO,
        about: "the Copy to dialog browsing the home folder with one folder chosen",
        build: |h, home| {
            with_selection(h, home, &["notes.txt", "todo.md"]);
            h.send(Msg::Pick(PickMsg::Start(Op::Copy)));
            h.send(Msg::Pick(PickMsg::Go(home.to_path_buf())));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
            h.send(Msg::Pick(PickMsg::Choose(1)));
        },
    },
    Screen {
        id: id::COPY_TO_NEW,
        about: "the Copy to dialog with the name field of a new folder and a name that is taken",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            h.send(Msg::Pick(PickMsg::Start(Op::Copy)));
            h.send(Msg::Pick(PickMsg::Go(home.to_path_buf())));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| !p.loading));
            h.send(Msg::Pick(PickMsg::NewFolder));
            h.send(Msg::Pick(PickMsg::NewName("Documents".to_owned())));
            h.send(Msg::Pick(PickMsg::CreateFolder));
            h.wait_until(WAIT, |a| a.folder_pick.as_ref().is_some_and(|p| p.new_error.is_some()));
        },
    },
    Screen {
        id: id::DROP_PLACE,
        about: "a file dragged onto a bookmark in the sidebar, which is marked as the drop target",
        build: |h, home| {
            with_selection(h, home, &["notes.txt"]);
            let Some(row) = h.app().tab().entries().position(|e| e.name() == "notes.txt") else {
                return;
            };
            let (Ok(from), Ok(place)) = (h.rect(format!("t0-row-{row}").as_str()), h.rect("place-1000")) else {
                return;
            };
            let onto = (place.x + place.width / 2.0, place.y + place.height / 2.0);
            let _ = h.press_down(Selector::Point(from.x + 40.0, from.y + 5.0));
            let _ = h.drag_to(onto.0, onto.1);
        },
    },
];
