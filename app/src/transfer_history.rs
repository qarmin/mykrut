//! The "Finished transfers" dialog: one row per finished copy or move with its icon, what went where, the outcome
//! (in the danger color when cancelled or with failures) and a Show button that opens the destination with the first
//! item selected.

use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Space, Task, ViewCx},
    ir::{Align, Dimension},
    widgets::{button, column, dialog, error_text, muted, row},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    transfer::Finished,
    view::fill,
};

const ICON: u32 = 20;

fn history_row(cx: &ViewCx, index: usize, done: &Finished) -> Element<Msg> {
    let key = format!("history-{index}");
    let (verb, icon) = match done.op {
        Op::Copy => (tr("Copy"), "copy"),
        Op::Move => (tr("Move"), "cut"),
    };
    let result_key = format!("{key}-result");
    let result = if done.incomplete {
        error_text(&result_key, done.result.clone())
    } else {
        muted(&result_key, done.result.clone())
    };
    let texts = fill(column(
        cx,
        &format!("{key}-texts"),
        Space::Xs,
        [
            Element::text(format!("{key}-title"), format!("{verb} {}", done.label)).ellipsis(),
            result,
        ],
    ));
    let still_there = done.first.as_ref().is_some_and(|p| p.symlink_metadata().is_ok());
    let show = button(cx, format!("{key}-show"), tr("Show"))
        .ghost()
        .disabled(!still_there)
        .on_press(Msg::ShowTransferred(index));
    row(
        cx,
        &key,
        Space::Sm,
        [crate::icons::mono(format!("{key}-icon"), icon, ICON), texts, show],
    )
    .map_node(|mut node| {
        node.layout.align_items = Align::Center;
        node.layout.size.width = Dimension::Percent(100.0);
        node
    })
}

impl FileManager {
    pub(crate) fn transfer_history_view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut body: Vec<Element<Msg>> = if self.transfer_history.is_empty() {
            vec![muted("history-empty", tr("No copies or moves finished yet."))]
        } else {
            let rows = self
                .transfer_history
                .iter()
                .enumerate()
                .map(|(i, done)| history_row(cx, i, done));
            vec![column(cx, "history-list", Space::Md, rows)]
        };
        body.push(row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "history-clear", tr("Clear"))
                    .ghost()
                    .disabled(self.transfer_history.is_empty())
                    .on_press(Msg::ClearTransferHistory),
                button(cx, "dialog-cancel", tr("Close"))
                    .primary()
                    .on_press(Msg::DialogCancel),
            ],
        ));
        crate::dialogs::dismissable(dialog(cx, "dialog", tr("Finished transfers"), body), Msg::DialogCancel)
    }

    /// Opens the folder a finished transfer wrote into, its first item selected.
    pub(crate) fn show_transferred(&mut self, index: usize) -> Task<Msg> {
        let Some(first) = self.transfer_history.get(index).and_then(|d| d.first.clone()) else {
            return Task::none();
        };
        let Some(folder) = first.parent().map(std::path::Path::to_path_buf) else {
            return Task::none();
        };
        self.dialog = None;
        let task = self.tab_mut().navigate(folder, true);
        self.tab_mut().locate = Some(first);
        task
    }
}
