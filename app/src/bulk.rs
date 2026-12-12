use std::collections::HashSet;
use std::path::PathBuf;

use mykrut_core::bulk_rename::render_batch;
use mykrut_core::validate_name;
use zelazo::app::{Element, Space, ViewCx};
use zelazo::widgets::{ElementExt, button, dialog, label, muted, row, text_input};

use crate::dialogs::dismissable;
use crate::model::{FileManager, Msg};
use crate::undo::UndoOp;

const PREVIEW_ROWS: usize = 6;

pub const DEFAULT_PATTERN: &str = "{name}_{3:idx}{ext.}";
pub const PATTERN_HELP: &str = "{name} {ext} {ext.} {idx} {3:idx}";

fn names_of(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            p.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect()
}

/// The new names for `paths`, or why the pattern cannot be applied.
pub fn plan(paths: &[PathBuf], pattern: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let new_names = render_batch(pattern, &names_of(paths));
    let mut seen = HashSet::new();
    let sources: HashSet<&PathBuf> = paths.iter().collect();
    let mut pairs = Vec::new();
    for (from, name) in paths.iter().zip(&new_names) {
        validate_name(name).map_err(|e| e.to_string())?;
        let to = from.parent().map_or_else(|| PathBuf::from(name), |p| p.join(name));
        if !seen.insert(to.clone()) {
            return Err(format!("\"{name}\" would be used twice"));
        }
        if &to != from && std::fs::symlink_metadata(&to).is_ok() && !sources.contains(&to) {
            return Err(format!("\"{name}\" already exists"));
        }
        pairs.push((from.clone(), to));
    }
    Ok(pairs)
}

/// Renames through temporary names so that names may be exchanged inside the batch.
pub fn apply(paths: &[PathBuf], pattern: &str) -> Result<Vec<UndoOp>, String> {
    let pairs: Vec<_> = plan(paths, pattern)?.into_iter().filter(|(f, t)| f != t).collect();
    let mut staged = Vec::new();
    for (i, (from, to)) in pairs.iter().enumerate() {
        let tmp = from.with_file_name(format!(".mykrut-rename-{}-{i}", std::process::id()));
        std::fs::rename(from, &tmp).map_err(|e| format!("{}: {e}", from.display()))?;
        staged.push((tmp, to.clone()));
    }
    for (tmp, to) in &staged {
        std::fs::rename(tmp, to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(pairs
        .into_iter()
        .map(|(from, to)| UndoOp::Rename { from, to })
        .collect())
}

impl FileManager {
    pub(crate) fn bulk_dialog(&self, cx: &ViewCx, paths: &[PathBuf]) -> Element<Msg> {
        let field = text_input(cx, "dialog-name", "Pattern", self.dialog_text.clone())
            .build()
            .on_input(Msg::DialogInput)
            .on_submit(|_| Msg::DialogOk);
        let preview = plan(paths, &self.dialog_text);
        let mut body = vec![muted("bulk-help", PATTERN_HELP), field];
        match &preview {
            Ok(pairs) => {
                for (i, (from, to)) in pairs.iter().take(PREVIEW_ROWS).enumerate() {
                    let show = |p: &PathBuf| {
                        p.file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                    };
                    body.push(label(
                        &format!("bulk-row-{i}"),
                        format!("{} -> {}", show(from), show(to)),
                    ));
                }
                if pairs.len() > PREVIEW_ROWS {
                    body.push(muted(
                        "bulk-more",
                        format!("... and {} more", pairs.len() - PREVIEW_ROWS),
                    ));
                }
            }
            Err(e) => body.push(zelazo::widgets::error_text("bulk-error", e.clone())),
        }
        body.push(row(
            cx,
            "dialog-buttons",
            Space::Sm,
            [
                button(cx, "dialog-cancel", "Cancel")
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "dialog-ok", "Rename")
                    .primary()
                    .disabled(preview.is_err())
                    .on_press(Msg::DialogOk),
            ],
        ));
        dismissable(dialog(cx, "dialog", "Bulk rename", body), Msg::DialogCancel)
    }
}
