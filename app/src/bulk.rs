//! Renaming several items at once: a template, find and replace, or a change of letter case, with a preview.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mykrut_core::{bulk_rename::render_batch, validate_name};

use crate::{
    i18n::tr,
    model::{Dialog, FileManager},
    undo::UndoOp,
};

pub const DEFAULT_PATTERN: &str = "{name}_{3:idx}{ext.}";
pub const PATTERN_HELP: &str =
    "{name} name, {ext} extension, {ext.} with the dot, {idx} number, {3:idx} padded to 3 digits";

/// How the new names are made; the tabs of the dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BulkMode {
    #[default]
    Template,
    Replace,
    Case,
}

impl BulkMode {
    pub const ALL: [Self; 3] = [Self::Template, Self::Replace, Self::Case];

    pub fn label(self) -> &'static str {
        match self {
            Self::Template => tr("Template"),
            Self::Replace => tr("Find and replace"),
            Self::Case => tr("Letter case"),
        }
    }
}

/// A change of letter case; it applies to the name before the extension.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextCase {
    #[default]
    Lower,
    Upper,
    Title,
}

impl TextCase {
    pub const ALL: [Self; 3] = [Self::Lower, Self::Upper, Self::Title];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lower => tr("lowercase"),
            Self::Upper => tr("UPPERCASE"),
            Self::Title => tr("Title Case"),
        }
    }

    fn apply(self, text: &str) -> String {
        match self {
            Self::Lower => text.to_lowercase(),
            Self::Upper => text.to_uppercase(),
            Self::Title => title_case(text),
        }
    }
}

fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word_start = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if word_start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            word_start = false;
        } else {
            out.push(c);
            word_start = true;
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BulkMsg {
    Mode(BulkMode),
    Find(String),
    Replace(String),
    MatchCase(bool),
    Case(TextCase),
}

/// The inputs of the dialog besides the template (kept in `dialog_text`) and the preview computed from them.
#[derive(Default)]
pub struct BulkForm {
    pub mode: BulkMode,
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    pub case: TextCase,
    pub preview: Option<Result<Vec<(PathBuf, PathBuf)>, String>>,
}

/// What a bulk rename does to every name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    Template(String),
    Replace {
        find: String,
        replace: String,
        match_case: bool,
    },
    Case(TextCase),
}

impl BulkForm {
    pub fn rule(&self, template: &str) -> Rule {
        match self.mode {
            BulkMode::Template => Rule::Template(template.to_owned()),
            BulkMode::Replace => Rule::Replace {
                find: self.find.clone(),
                replace: self.replace.clone(),
                match_case: self.match_case,
            },
            BulkMode::Case => Rule::Case(self.case),
        }
    }
}

fn names_of(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            p.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect()
}

fn replace_all(name: &str, find: &str, replace: &str, match_case: bool) -> String {
    if find.is_empty() {
        return name.to_owned();
    }
    if match_case {
        return name.replace(find, replace);
    }
    let lower_name = name.to_lowercase();
    let lower_find = find.to_lowercase();
    // lowercasing may change byte lengths (e.g. some Unicode letters); then only exact matches are replaced
    if lower_name.len() != name.len() || lower_find.len() != find.len() {
        return name.replace(find, replace);
    }
    let mut out = String::with_capacity(name.len());
    let mut rest = 0;
    for (at, _) in lower_name.match_indices(&lower_find) {
        out.push_str(name.get(rest..at).unwrap_or_default());
        out.push_str(replace);
        rest = at + find.len();
    }
    out.push_str(name.get(rest..).unwrap_or_default());
    out
}

fn change_case(name: &str, case: TextCase) -> String {
    match name.rfind('.').filter(|dot| *dot > 0) {
        Some(dot) => {
            let (stem, ext) = name.split_at(dot);
            format!("{}{ext}", case.apply(stem))
        }
        None => case.apply(name),
    }
}

pub fn new_names(paths: &[PathBuf], rule: &Rule) -> Vec<String> {
    let names = names_of(paths);
    match rule {
        Rule::Template(pattern) => render_batch(pattern, &names),
        Rule::Replace {
            find,
            replace,
            match_case,
        } => names
            .iter()
            .map(|n| replace_all(n, find, replace, *match_case))
            .collect(),
        Rule::Case(case) => names.iter().map(|n| change_case(n, *case)).collect(),
    }
}

/// Whether `to` names an existing item other than `from` (on a case-insensitive file system a case change of `from`
/// finds `from` itself).
fn taken_by_another(from: &Path, to: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::symlink_metadata(to), std::fs::symlink_metadata(from)) {
        (Ok(there), Ok(here)) => (there.dev(), there.ino()) != (here.dev(), here.ino()),
        (Ok(_), Err(_)) => true,
        (Err(_), _) => false,
    }
}

/// The new names for `paths`, or why the rule cannot be applied.
pub fn plan(paths: &[PathBuf], rule: &Rule) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let names = new_names(paths, rule);
    let mut seen = HashSet::new();
    let sources: HashSet<&PathBuf> = paths.iter().collect();
    let mut pairs = Vec::new();
    for (from, name) in paths.iter().zip(&names) {
        validate_name(name).map_err(|e| e.to_string())?;
        let to = from.parent().map_or_else(|| PathBuf::from(name), |p| p.join(name));
        if !seen.insert(to.clone()) {
            return Err(format!("\"{name}\" would be used twice"));
        }
        if &to != from && !sources.contains(&to) && taken_by_another(from, &to) {
            return Err(format!("\"{name}\" already exists"));
        }
        pairs.push((from.clone(), to));
    }
    Ok(pairs)
}

/// Renames through temporary names so that names may be exchanged inside the batch; a failure restores every name.
pub fn apply(paths: &[PathBuf], rule: &Rule) -> Result<Vec<UndoOp>, String> {
    let pairs: Vec<_> = plan(paths, rule)?.into_iter().filter(|(f, t)| f != t).collect();
    if pairs.is_empty() {
        return Err(tr("No name changes").to_owned());
    }
    mykrut_core::bulk_apply::apply(&pairs).map_err(|e| e.to_string())?;
    Ok(pairs
        .into_iter()
        .map(|(from, to)| UndoOp::Rename { from, to })
        .collect())
}

impl FileManager {
    pub(crate) fn start_bulk_rename(&mut self, paths: Vec<PathBuf>) {
        self.bulk = BulkForm::default();
        self.start_dialog(Dialog::BulkRename(paths), DEFAULT_PATTERN.to_owned());
        self.refresh_bulk_preview();
    }

    /// The preview stats every target, so it is made when an input changes, not in every frame.
    pub(crate) fn refresh_bulk_preview(&mut self) {
        let Some(Dialog::BulkRename(paths)) = &self.dialog else {
            return;
        };
        let rule = self.bulk.rule(&self.dialog_text);
        self.bulk.preview = Some(plan(paths, &rule));
    }

    pub(crate) fn apply_bulk(&mut self, msg: BulkMsg) {
        match msg {
            BulkMsg::Mode(mode) => self.bulk.mode = mode,
            BulkMsg::Find(text) => self.bulk.find = text,
            BulkMsg::Replace(text) => self.bulk.replace = text,
            BulkMsg::MatchCase(on) => self.bulk.match_case = on,
            BulkMsg::Case(case) => self.bulk.case = case,
        }
        self.refresh_bulk_preview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_and_replace_ignores_case_unless_asked() {
        assert_eq!(replace_all("IMG_001.JPG", "img_", "Trip ", false), "Trip 001.JPG");
        assert_eq!(replace_all("IMG_001.JPG", "img_", "Trip ", true), "IMG_001.JPG");
        assert_eq!(replace_all("a-b-c", "-", "_", true), "a_b_c");
        assert_eq!(replace_all("same", "", "x", false), "same");
    }

    #[test]
    fn letter_case_changes_the_name_and_keeps_the_extension() {
        assert_eq!(
            change_case("my holiday photo.JPG", TextCase::Title),
            "My Holiday Photo.JPG"
        );
        assert_eq!(change_case("Report.PDF", TextCase::Upper), "REPORT.PDF");
        assert_eq!(change_case(".bashrc", TextCase::Upper), ".BASHRC");
        assert_eq!(change_case("ŻÓŁW.txt", TextCase::Lower), "żółw.txt");
    }
}
