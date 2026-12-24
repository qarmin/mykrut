//! Undo and redo: the stacks, the offer in the status bar and what follows a step that went back or forth.

use std::time::Duration;

use zelazo::app::{Element, Task, ViewCx};

use crate::{
    i18n::{tr, trf, trn},
    model::{FileManager, Msg},
    status_bar::status_button,
    undo_op::{Turned, UndoOp},
};

const UNDO_OFFER_TIMER: &str = "undo-offer";
const UNDO_OFFER_TIME: Duration = Duration::from_secs(8);
pub(crate) const UNDO_OFFER_BUTTON: &str = "status-undo";

impl FileManager {
    /// Shows the Undo button after a message recorded a step (`depth` is the stack before it) and hides it later.
    pub(crate) fn offer_undo(&mut self, depth: usize) -> Task<Msg> {
        match self.undo_stack.len().cmp(&depth) {
            std::cmp::Ordering::Greater => {
                self.undo_offer = true;
                Task::timer(UNDO_OFFER_TIMER, UNDO_OFFER_TIME, Msg::UndoOfferExpired)
            }
            std::cmp::Ordering::Less => {
                self.undo_offer = false;
                Task::none()
            }
            std::cmp::Ordering::Equal => Task::none(),
        }
    }

    /// The status bar button of the offer; an empty slot when there is nothing to offer.
    pub(crate) fn undo_offer_button(&self, cx: &ViewCx) -> Element<Msg> {
        match self.undo_stack.last().filter(|_| self.undo_offer) {
            Some(op) => {
                let label = trf("Undo {step}", &[("step", tr(op.what()))]);
                status_button(cx, UNDO_OFFER_BUTTON, label, Msg::Undo)
            }
            None => Element::container(UNDO_OFFER_BUTTON),
        }
    }

    pub(crate) fn record(&mut self, op: UndoOp) {
        self.follow_paths(&op, false);
        self.select_results(&op, false);
        self.undo_stack.push(op);
        self.redo_stack.clear();
    }

    /// Keeps what is stored by path (stars, pins, folder icons) with the items the step moved.
    fn follow_paths(&mut self, op: &UndoOp, undone: bool) {
        self.follow_stars(op, undone);
        self.follow_pins(op, undone);
        self.follow_colors(op, undone);
        self.follow_pictures(op, undone);
        self.follow_results(op, undone);
    }

    pub(crate) fn apply_undo(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(msg, Msg::Undo | Msg::Redo) {
            self.mark_selections();
        }
        match msg {
            Msg::Undo => {
                let Some(op) = self.undo_stack.pop() else {
                    return Task::none();
                };
                return Task::run(move || Msg::UndoDone {
                    turned: op.undo(),
                    undone: true,
                });
            }
            Msg::Redo => {
                let Some(op) = self.redo_stack.pop() else {
                    return Task::none();
                };
                return Task::run(move || Msg::UndoDone {
                    turned: op.redo(),
                    undone: false,
                });
            }
            Msg::UndoDone { turned, undone } => {
                self.turned(turned, undone);
                return self.reload_all();
            }
            Msg::UndoOfferExpired => self.undo_offer = false,
            Msg::Done { note, op } => {
                self.status_note = Some(note);
                if let Some(op) = op {
                    self.record(op);
                }
                return self.reload_all();
            }
            _ => {}
        }
        Task::none()
    }

    /// Undoing (`undone`) or redoing a step ended: the part that went through changes sides, the rest can be tried
    /// once more and then makes way for the steps before it.
    fn turned(&mut self, turned: Turned, undone: bool) {
        let Turned { done, left, error } = turned;
        if let Some(op) = &done {
            self.follow_paths(op, undone);
            self.select_results(op, undone);
            self.status_note = Some(turned_note(op, undone));
        }
        self.error = error;
        let gave_up = done.is_none() && left.is_some() && left == self.undo_stuck;
        self.undo_stuck = left.clone().filter(|_| !gave_up);
        let left = left.filter(|_| !gave_up);
        let (from, to) = if undone {
            (&mut self.undo_stack, &mut self.redo_stack)
        } else {
            (&mut self.redo_stack, &mut self.undo_stack)
        };
        from.extend(left);
        to.extend(done);
    }
}

fn turned_note(op: &UndoOp, undone: bool) -> String {
    let lost = op.lost() as u64;
    if !undone {
        return tr("Redone").to_owned();
    }
    if lost == 0 {
        return tr("Undone").to_owned();
    }
    let (one, other) = if op.is_empty() {
        (
            "Not undone: {n} replaced item cannot be brought back",
            "Not undone: {n} replaced items cannot be brought back",
        )
    } else {
        (
            "Undone, but {n} replaced item cannot be brought back",
            "Undone, but {n} replaced items cannot be brought back",
        )
    };
    trn(lost, one, other, &[])
}
