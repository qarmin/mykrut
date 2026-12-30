//! Renaming several items at once: a template, find and replace, or a change of letter case, with a preview.

use std::{
    cmp::Reverse,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use mykrut_core::{
    bulk_apply::{self, depth},
    bulk_rename::{Facts, parse, render},
    validate_name,
};
use zelazo::app::Task;

use crate::{
    bulk_facts::{FactsOf, Part},
    dialogs::NAME_FIELD,
    i18n::{tr, trf},
    model::{Dialog, FileManager, Msg},
    undo_op::UndoOp,
};

pub const DEFAULT_PATTERN: &str = "{name}_{3:idx}{ext.}";
pub const PATTERN_HELP: &str = "{3:idx} is a number padded to 3 digits, {ext.} the extension with its dot; {date} is when a photo was taken, else when the file was changed";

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
    Insert(Part),
    FactsRead(FactsOf),
    /// The names made from the inputs of the dialog opened in this round are checked.
    Checked(u64, Plan),
}

/// The old and new path of every item, or why the names cannot be used.
pub type Plan = Result<Vec<(PathBuf, PathBuf)>, String>;

/// The inputs of the dialog besides the template (kept in `dialog_text`) and the preview computed from them.
#[derive(Default)]
pub struct BulkForm {
    pub mode: BulkMode,
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    pub case: TextCase,
    pub facts: Arc<FactsOf>,
    /// Workers are reading facts; the preview waits for them.
    pub reading: bool,
    /// A worker checks names; what is typed meanwhile is checked after that.
    checking: bool,
    check_again: bool,
    /// Tells the checks of this dialog from those of an earlier one.
    round: u64,
    pub preview: Option<Plan>,
}

/// What a bulk rename does to every name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    Template {
        pattern: String,
        facts: Arc<FactsOf>,
    },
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
            BulkMode::Template => Rule::Template {
                pattern: template.to_owned(),
                facts: Arc::clone(&self.facts),
            },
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
        Rule::Template { pattern, facts } => {
            let (segments, unknown) = (parse(pattern), Facts::new());
            let named = paths.iter().zip(&names).enumerate();
            named
                .map(|(i, (path, name))| render(&segments, i + 1, name, facts.get(path).unwrap_or(&unknown)))
                .collect()
        }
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
pub fn plan(paths: &[PathBuf], rule: &Rule) -> Plan {
    let names = new_names(paths, rule);
    let mut seen = HashSet::new();
    let sources: HashSet<&PathBuf> = paths.iter().collect();
    let mut pairs = Vec::new();
    for (from, name) in paths.iter().zip(&names) {
        validate_name(name).map_err(|e| crate::errors::file_op(&e))?;
        let unchanged = from
            .file_name()
            .is_some_and(|own| own.to_string_lossy() == name.as_str());
        let to = if unchanged {
            // not made of `name`, which is no copy of a name that is not UTF-8
            from.clone()
        } else {
            from.parent().map_or_else(|| PathBuf::from(name), |p| p.join(name))
        };
        if !seen.insert(to.clone()) {
            return Err(trf("\"{name}\" would be used twice", &[("name", name)]));
        }
        if &to != from && !sources.contains(&to) && taken_by_another(from, &to) {
            return Err(trf("\"{name}\" already exists", &[("name", name)]));
        }
        pairs.push((from.clone(), to));
    }
    Ok(pairs)
}

/// Renames through temporary names so that names may be exchanged inside the batch; a failure restores every name.
pub fn apply(paths: &[PathBuf], rule: &Rule) -> Result<Vec<UndoOp>, String> {
    let mut pairs: Vec<_> = plan(paths, rule)?.into_iter().filter(|(f, t)| f != t).collect();
    pairs.sort_by_key(|(from, _)| Reverse(depth(from)));
    if pairs.is_empty() {
        return Err(tr("No name changes").to_owned());
    }
    bulk_apply::apply(&pairs).map_err(|e| crate::errors::renaming(&e))?;
    Ok(pairs
        .into_iter()
        .map(|(from, to)| UndoOp::Rename { from, to })
        .collect())
}

impl FileManager {
    pub(crate) fn start_bulk_rename(&mut self, paths: Vec<PathBuf>) -> Task<Msg> {
        self.bulk = BulkForm {
            round: self.bulk.round + 1,
            ..BulkForm::default()
        };
        self.start_dialog(Dialog::BulkRename(paths), DEFAULT_PATTERN.to_owned());
        // a part picked first goes in front of the extension
        let caret = DEFAULT_PATTERN.trim_end_matches("{ext.}").chars().count();
        Task::batch([
            Task::focus(NAME_FIELD),
            Task::select_text(NAME_FIELD, caret, caret),
            self.refresh_bulk_preview(),
        ])
    }

    /// The preview stats every target, which a slow disk takes its time for: a worker makes it when an input changes,
    /// and the last one stays until then.
    pub(crate) fn refresh_bulk_preview(&mut self) -> Task<Msg> {
        if let Some(reading) = self.missing_facts() {
            self.bulk.preview = None;
            return reading;
        }
        let Some(Dialog::BulkRename(paths)) = &self.dialog else {
            return Task::none();
        };
        if std::mem::replace(&mut self.bulk.checking, true) {
            self.bulk.check_again = true;
            return Task::none();
        }
        let (paths, rule, round) = (paths.clone(), self.bulk.rule(&self.dialog_text), self.bulk.round);
        let Some(first) = paths.first().cloned() else {
            return Task::none();
        };
        crate::apart::run(first, move |_| Msg::Bulk(BulkMsg::Checked(round, plan(&paths, &rule))))
    }

    fn bulk_checked(&mut self, round: u64, plan: Plan) -> Task<Msg> {
        if round != self.bulk.round {
            return Task::none();
        }
        self.bulk.checking = false;
        self.bulk.preview = Some(plan);
        if std::mem::take(&mut self.bulk.check_again) {
            return self.refresh_bulk_preview();
        }
        Task::none()
    }

    pub(crate) fn apply_bulk(&mut self, msg: BulkMsg) -> Task<Msg> {
        match msg {
            BulkMsg::Mode(mode) => self.bulk.mode = mode,
            BulkMsg::Find(text) => self.bulk.find = text,
            BulkMsg::Replace(text) => self.bulk.replace = text,
            BulkMsg::MatchCase(on) => self.bulk.match_case = on,
            BulkMsg::Case(case) => self.bulk.case = case,
            BulkMsg::Insert(part) => return Self::insert_part(part),
            BulkMsg::FactsRead(facts) => self.add_facts(facts),
            BulkMsg::Checked(round, plan) => return self.bulk_checked(round, plan),
        }
        self.refresh_bulk_preview()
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
    fn a_name_that_is_not_utf8_stays_when_the_rule_does_not_change_it() {
        use std::os::unix::ffi::OsStrExt;
        let odd = Path::new("/d").join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt"));
        let rule = Rule::Replace {
            find: "b".to_owned(),
            replace: "c".to_owned(),
            match_case: true,
        };
        let pairs = plan(&[odd.clone(), "/d/ab".into()], &rule).unwrap();
        assert_eq!(pairs, [(odd.clone(), odd), ("/d/ab".into(), "/d/ac".into())]);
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
