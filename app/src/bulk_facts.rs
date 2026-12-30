//! Facts for bulk rename templates (`{date}`, `{artist}`...): read from the files on workers once a template asks for
//! them, and kept while the dialog is open.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use mykrut_core::{
    bulk_rename::{Fact, Facts, name_part, needs_facts},
    media_meta,
};
use rayon::prelude::*;
use zelazo::app::Task;

use crate::{
    bulk::{BulkMode, BulkMsg},
    dialogs::NAME_FIELD,
    format_util::{calendar, local_secs},
    i18n::tr,
    model::{Dialog, FileManager, Msg},
};

pub type FactsOf = HashMap<PathBuf, Facts>;

const SECS_PER_MINUTE: i64 = 60;

/// The parts of a template offered as buttons; `Extension` stands with its dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Name,
    Number,
    Extension,
    Fact(Fact),
}

impl Part {
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::Name, Self::Number, Self::Extension]
            .into_iter()
            .chain(Fact::ALL.map(Self::Fact))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => tr("Name"),
            Self::Number => tr("Number"),
            Self::Extension => tr("Extension"),
            Self::Fact(Fact::Date) => tr("Date"),
            Self::Fact(Fact::Time) => tr("Time"),
            Self::Fact(Fact::Camera) => tr("Camera"),
            Self::Fact(Fact::Title) => tr("Title"),
            Self::Fact(Fact::Artist) => tr("Artist"),
            Self::Fact(Fact::Album) => tr("Album"),
            Self::Fact(Fact::Track) => tr("Track"),
        }
    }

    pub fn token(self) -> String {
        match self {
            Self::Name => "{name}".to_owned(),
            Self::Number => "{3:idx}".to_owned(),
            Self::Extension => "{ext.}".to_owned(),
            Self::Fact(fact) => format!("{{{}}}", fact.token()),
        }
    }
}

/// The date and time of an EXIF moment (`2024:05:01 10:21:05`), dashed so they can stand in a file name.
fn taken_moment(taken: &str) -> Option<(String, String)> {
    let (date, time) = taken.trim().split_once(' ')?;
    let numbers = |text: &str| {
        let parts: Vec<u32> = text.split(':').map_while(|part| part.parse().ok()).collect();
        <[u32; 3]>::try_from(parts).ok()
    };
    let [year, month, day] = numbers(date)?;
    let [hour, minute, second] = numbers(time)?;
    // a camera whose clock was never set writes zeros
    (year > 0 && month > 0 && day > 0).then(|| {
        (
            format!("{year:04}-{month:02}-{day:02}"),
            format!("{hour:02}-{minute:02}-{second:02}"),
        )
    })
}

fn changed_moment(path: &Path) -> Option<(String, String)> {
    let local = local_secs(std::fs::symlink_metadata(path).ok()?.modified().ok()?)?;
    let (year, month, day, hour, minute) = calendar(local);
    let second = local.rem_euclid(SECS_PER_MINUTE);
    Some((
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{hour:02}-{minute:02}-{second:02}"),
    ))
}

fn read_facts(path: &Path) -> Facts {
    let media = media_meta::facts(path);
    let moment = media
        .taken
        .as_deref()
        .and_then(taken_moment)
        .or_else(|| changed_moment(path));
    let (date, time) = moment.unzip();
    [
        (Fact::Date, date),
        (Fact::Time, time),
        (Fact::Camera, media.camera),
        (Fact::Title, media.title),
        (Fact::Artist, media.artist),
        (Fact::Album, media.album),
        (Fact::Track, media.track.map(|track| format!("{track:02}"))),
    ]
    .into_iter()
    .filter_map(|(fact, value)| Some((fact, name_part(&value?))))
    .collect()
}

impl FileManager {
    /// Starts reading what the template asks for; `None` when nothing is missing.
    pub(crate) fn missing_facts(&mut self) -> Option<Task<Msg>> {
        let Some(Dialog::BulkRename(paths)) = &self.dialog else {
            return None;
        };
        if self.bulk.mode != BulkMode::Template || !needs_facts(&self.dialog_text) {
            return None;
        }
        let missing: Vec<PathBuf> = paths
            .iter()
            .filter(|path| !self.bulk.facts.contains_key(*path))
            .cloned()
            .collect();
        if missing.is_empty() {
            return None;
        }
        if std::mem::replace(&mut self.bulk.reading, true) {
            return Some(Task::none());
        }
        Some(Task::run(move || {
            let facts = missing
                .into_par_iter()
                .map(|path| {
                    let facts = read_facts(&path);
                    (path, facts)
                })
                .collect();
            Msg::Bulk(BulkMsg::FactsRead(facts))
        }))
    }

    pub(crate) fn add_facts(&mut self, facts: FactsOf) {
        Arc::make_mut(&mut self.bulk.facts).extend(facts);
        self.bulk.reading = false;
    }

    /// Writes a part at the caret of the template.
    pub(crate) fn insert_part(part: Part) -> Task<Msg> {
        Task::batch([Task::focus(NAME_FIELD), Task::type_text(part.token())])
    }
}

#[cfg(test)]
mod tests {
    use super::taken_moment;

    #[test]
    fn the_moment_a_photo_was_taken_becomes_a_date_and_a_time_for_names() {
        assert_eq!(
            taken_moment("2024:05:01 10:21:05"),
            Some(("2024-05-01".to_owned(), "10-21-05".to_owned()))
        );
        assert_eq!(taken_moment("0000:00:00 00:00:00"), None);
        assert_eq!(taken_moment("yesterday"), None);
    }
}
