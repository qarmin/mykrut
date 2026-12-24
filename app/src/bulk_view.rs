use std::path::{Path, PathBuf};

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Role, Size},
    widgets::{
        ElementExt, button, checkbox, dialog_with_width, error_text, label, muted, radio_group, row_wrap, tabs,
        text_input, virtual_list,
    },
};

use crate::{
    bulk::{BulkMode, BulkMsg, PATTERN_HELP, TextCase},
    bulk_facts::Part,
    dialog_fit::dismissable,
    i18n::{tr, trn},
    icons,
    model::{FileManager, Msg},
    text_fields::FieldMenu,
    view::fill,
};

const DIALOG_WIDTH: f32 = 560.0;
/// The tallest mode (find and replace) sets the height of every tab, so the preview does not jump.
const MODE_MIN_HEIGHT: f32 = 160.0;
const PREVIEW_ROW_HEIGHT: f32 = 26.0;
const PREVIEW_HEIGHT: f32 = 182.0;

const ARROW_ICON: &str = "forward";
const ARROW_SIZE: u32 = 14;

fn preview_row_layout(cx: &ViewCx) -> LayoutStyle {
    LayoutStyle {
        align_items: Align::Center,
        gap: cx.space(Space::Sm),
        padding: Edges::symmetric(0.0, 8.0),
        size: Size {
            width: Dimension::Percent(100.0),
            height: Dimension::Px(PREVIEW_ROW_HEIGHT),
        },
        ..LayoutStyle::default()
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl FileManager {
    fn bulk_mode_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let form = &self.bulk;
        match form.mode {
            BulkMode::Template => vec![
                text_input(cx, "dialog-name", tr("Pattern"), self.dialog_text.clone())
                    .build()
                    .with_menu(cx)
                    .on_input(Msg::DialogInput)
                    .on_submit(|_| Msg::DialogOk),
                row_wrap(
                    cx,
                    "bulk-parts",
                    Space::Xs,
                    Part::all().enumerate().map(|(i, part)| {
                        button(cx, format!("bulk-part-{i}"), part.label())
                            .secondary()
                            .on_press(Msg::Bulk(BulkMsg::Insert(part)))
                    }),
                ),
                muted("bulk-help", tr(PATTERN_HELP)),
            ],
            BulkMode::Replace => vec![
                muted("bulk-find-label", tr("Find")),
                text_input(cx, "bulk-find", tr("Find"), form.find.clone())
                    .build()
                    .with_menu(cx)
                    .on_input(|t| Msg::Bulk(BulkMsg::Find(t)))
                    .on_submit(|_| Msg::DialogOk),
                muted("bulk-replace-label", tr("Replace with")),
                text_input(cx, "bulk-replace", tr("Replace with"), form.replace.clone())
                    .placeholder(tr("Nothing removes the found text"))
                    .build()
                    .with_menu(cx)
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
                let key = format!("bulk-row-{i}");
                let new_name = if from == to {
                    muted(&format!("{key}-to"), file_name(to))
                } else {
                    label(&format!("{key}-to"), file_name(to))
                };
                Element::new(key.clone(), Role::ListItem)
                    .named(file_name(from))
                    .layout(preview_row_layout(cx))
                    .child(fill(muted(&format!("{key}-from"), file_name(from)).ellipsis()))
                    .child(icons::mono(format!("{key}-arrow"), ARROW_ICON, ARROW_SIZE))
                    .child(fill(new_name.ellipsis()))
            })
    }

    /// The column titles over the preview, lined up with its two names.
    fn bulk_preview_header(cx: &ViewCx) -> Element<Msg> {
        Element::container("bulk-preview-header")
            .layout(preview_row_layout(cx))
            .child(fill(muted("bulk-preview-from", tr("Original name"))))
            .child(Element::container("bulk-preview-arrow-gap").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(ARROW_SIZE as f32),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            }))
            .child(fill(muted("bulk-preview-to", tr("New name"))))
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
                    trn(
                        changes as u64,
                        "{n} of {total} name changes",
                        "{n} of {total} names change",
                        &[("total", &pairs.len().to_string())],
                    ),
                ));
                body.push(Self::bulk_preview_header(cx));
                body.push(Self::bulk_preview(cx, pairs));
            }
            Some(Err(e)) => body.push(error_text("bulk-error", e.clone())),
            None => body.push(muted("bulk-reading", tr("Reading the files..."))),
        }
        body.push(crate::dialogs::footer(
            cx,
            "dialog-buttons",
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
