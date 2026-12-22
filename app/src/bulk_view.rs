use std::path::{Path, PathBuf};

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Role, Size},
    widgets::{
        ElementExt, button, checkbox, dialog_with_width, error_text, label, muted, radio_group, row, tabs, text_input,
        virtual_list,
    },
};

use crate::{
    bulk::{BulkMode, BulkMsg, PATTERN_HELP, TextCase},
    dialogs::dismissable,
    i18n::tr,
    model::{FileManager, Msg},
};

const DIALOG_WIDTH: f32 = 560.0;
/// The tallest mode (find and replace) sets the height of every tab, so the preview does not jump.
const MODE_MIN_HEIGHT: f32 = 160.0;
const PREVIEW_ROW_HEIGHT: f32 = 26.0;
const PREVIEW_HEIGHT: f32 = 182.0;

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl FileManager {
    fn bulk_mode_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let form = &self.bulk;
        match form.mode {
            BulkMode::Template => vec![
                muted("bulk-help", PATTERN_HELP),
                text_input(cx, "dialog-name", tr("Pattern"), self.dialog_text.clone())
                    .build()
                    .on_input(Msg::DialogInput)
                    .on_submit(|_| Msg::DialogOk),
            ],
            BulkMode::Replace => vec![
                muted("bulk-find-label", tr("Find")),
                text_input(cx, "bulk-find", tr("Find"), form.find.clone())
                    .build()
                    .on_input(|t| Msg::Bulk(BulkMsg::Find(t)))
                    .on_submit(|_| Msg::DialogOk),
                muted("bulk-replace-label", tr("Replace with")),
                text_input(cx, "bulk-replace", tr("Replace with"), form.replace.clone())
                    .placeholder(tr("Nothing removes the found text"))
                    .build()
                    .on_input(|t| Msg::Bulk(BulkMsg::Replace(t)))
                    .on_submit(|_| Msg::DialogOk),
                checkbox(cx, "bulk-match-case", tr("Match case"), form.match_case)
                    .on_toggle(|on| Msg::Bulk(BulkMsg::MatchCase(on))),
            ],
            BulkMode::Case => vec![
                radio_group(
                    cx,
                    "bulk-case",
                    tr("Letter case"),
                    TextCase::ALL.map(TextCase::label),
                    TextCase::ALL.iter().position(|c| *c == form.case),
                )
                .horizontal()
                .on_select(|i| Msg::Bulk(BulkMsg::Case(TextCase::ALL.get(i).copied().unwrap_or_default()))),
                muted("bulk-case-note", tr("The extension keeps its letters.")),
            ],
        }
    }

    fn bulk_preview(cx: &ViewCx, pairs: &[(PathBuf, PathBuf)]) -> Element<Msg> {
        virtual_list(cx, "bulk-preview", tr("Preview"), pairs.len(), PREVIEW_ROW_HEIGHT)
            .height(PREVIEW_HEIGHT)
            .build(|i| {
                let Some((from, to)) = pairs.get(i) else {
                    return Element::container(format!("bulk-row-empty-{i}"));
                };
                let text = format!("{} -> {}", file_name(from), file_name(to));
                let key = format!("bulk-row-{i}-text");
                let cell = if from == to {
                    muted(&key, text)
                } else {
                    label(&key, text)
                };
                Element::new(format!("bulk-row-{i}"), Role::ListItem)
                    .named(file_name(from))
                    .layout(LayoutStyle {
                        align_items: Align::Center,
                        padding: Edges::symmetric(0.0, 8.0),
                        size: Size {
                            width: Dimension::Percent(100.0),
                            height: Dimension::Px(PREVIEW_ROW_HEIGHT),
                        },
                        ..LayoutStyle::default()
                    })
                    .child(cell)
            })
    }

    pub(crate) fn bulk_dialog(&self, cx: &ViewCx, paths: &[PathBuf]) -> Element<Msg> {
        let panel = Element::container("bulk-mode-page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Sm),
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(MODE_MIN_HEIGHT),
                },
                ..LayoutStyle::default()
            })
            .with_children(self.bulk_mode_page(cx));
        let selected = BulkMode::ALL.iter().position(|m| *m == self.bulk.mode).unwrap_or(0);
        let modes = tabs(cx, "bulk-modes", BulkMode::ALL.map(BulkMode::label), selected).on_select(panel, |i| {
            Msg::Bulk(BulkMsg::Mode(BulkMode::ALL.get(i).copied().unwrap_or_default()))
        });
        let mut body = vec![modes];
        let mut changes = 0;
        match &self.bulk.preview {
            Some(Ok(pairs)) => {
                changes = pairs.iter().filter(|(f, t)| f != t).count();
                body.push(muted(
                    "bulk-summary",
                    format!("{changes} of {} names change", pairs.len()),
                ));
                body.push(Self::bulk_preview(cx, pairs));
            }
            Some(Err(e)) => body.push(error_text("bulk-error", e.clone())),
            None => {}
        }
        body.push(row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", tr("Rename"))
                    .primary()
                    .disabled(changes == 0)
                    .on_press(Msg::DialogOk),
            ],
        ));
        let title = crate::i18n::trn(paths.len() as u64, "Rename {n} item", "Rename {n} items", &[]);
        dismissable(
            dialog_with_width(cx, "dialog", &title, DIALOG_WIDTH, body),
            Msg::DialogCancel,
        )
    }
}
