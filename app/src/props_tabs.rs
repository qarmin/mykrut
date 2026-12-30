//! The extra tabs of the Properties dialog: the default application of the file's type and its checksum.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use mykrut_core::{
    checksum::{Algorithm, ChecksumError, file_digest},
    copy_progress::CancelFlag,
};
use zelazo::app::Task;

use crate::{
    default_app::{self, DesktopApp},
    i18n::tr,
    model::{FileManager, Msg},
};

const PROGRESS_GAP: Duration = Duration::from_millis(100);

/// The tabs of the Properties dialog; only those that apply to the selection are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PropsPage {
    #[default]
    General,
    Media,
    Permissions,
    OpenWith,
    Checksum,
}

impl PropsPage {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => tr("General"),
            Self::Media => tr("Media"),
            Self::Permissions => tr("Permissions"),
            Self::OpenWith => tr("Open With"),
            Self::Checksum => tr("Checksum"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropsMsg {
    Page(PropsPage),
    Algorithm(Algorithm),
    CancelChecksum,
    ChecksumProgress {
        token: u64,
        done: u64,
    },
    ChecksumDone {
        token: u64,
        algorithm: Algorithm,
        result: Result<String, String>,
    },
    Compare(String),
    CopyChecksum,
    App(usize),
    SetDefault,
    /// The "Apply to enclosed items" checkbox of a folder's Permissions tab.
    Enclosed(bool),
}

/// A single regular file: what the Open With and Checksum tabs work on.
pub struct FileFacts {
    pub path: PathBuf,
    pub mime: Option<String>,
    pub size: u64,
}

pub struct Running {
    token: u64,
    pub done: u64,
}

pub struct Checksum {
    pub algorithm: Algorithm,
    digests: [Option<String>; Algorithm::ALL.len()],
    pub running: Option<Running>,
    pub error: Option<String>,
    pub compare: String,
    token: u64,
    pub(crate) cancel: CancelFlag,
}

impl Default for Checksum {
    fn default() -> Self {
        Self {
            algorithm: Algorithm::Sha256,
            digests: Default::default(),
            running: None,
            error: None,
            compare: String::new(),
            token: 0,
            cancel: CancelFlag::new(),
        }
    }
}

fn slot(algorithm: Algorithm) -> usize {
    Algorithm::ALL.iter().position(|a| *a == algorithm).unwrap_or(0)
}

/// Whether a pasted checksum names the same digest: case, spaces and a trailing file name (`sha256sum` output) aside.
pub fn same_digest(digest: &str, pasted: &str) -> Option<bool> {
    let pasted = pasted.split_whitespace().next()?;
    Some(pasted.eq_ignore_ascii_case(digest))
}

impl Checksum {
    pub fn digest(&self) -> Option<&str> {
        self.digests.get(slot(self.algorithm))?.as_deref()
    }

    /// Starts hashing with the chosen algorithm unless its digest is known or already being computed.
    fn start(&mut self, file: &FileFacts) -> Task<Msg> {
        if self.digest().is_some() || self.running.is_some() {
            return Task::none();
        }
        self.cancel.cancel();
        self.cancel = CancelFlag::new();
        self.token += 1;
        self.error = None;
        self.running = Some(Running {
            token: self.token,
            done: 0,
        });
        let (token, algorithm, cancel, path) = (self.token, self.algorithm, self.cancel.clone(), file.path.clone());
        Task::stream(move |sender| {
            let mut last = Instant::now();
            let result = file_digest(&path, algorithm, &cancel, |done| {
                if last.elapsed() >= PROGRESS_GAP {
                    last = Instant::now();
                    sender.send(Msg::Props(PropsMsg::ChecksumProgress { token, done }));
                }
            });
            Msg::Props(PropsMsg::ChecksumDone {
                token,
                algorithm,
                result: result.map_err(|e| match e {
                    ChecksumError::NotAFile => tr("Not a regular file").to_owned(),
                    other => other.to_string(),
                }),
            })
        })
    }
}

pub struct Apps {
    pub list: Vec<DesktopApp>,
    pub default_id: Option<String>,
    pub chosen: Option<usize>,
}

impl Apps {
    fn load(mime: Option<&str>) -> Self {
        let list = default_app::apps_for_mime(mime);
        let default_id = mime.and_then(default_app::default_desktop_id);
        let chosen = default_id
            .as_ref()
            .and_then(|id| list.iter().position(|a| &a.id == id))
            .or_else(|| (!list.is_empty()).then_some(0));
        Self {
            list,
            default_id,
            chosen,
        }
    }

    pub fn default_name(&self) -> Option<&str> {
        let id = self.default_id.as_deref()?;
        Some(self.list.iter().find(|a| a.id == id).map_or(id, |a| a.name.as_str()))
    }

    pub fn chosen_is_default(&self) -> bool {
        self.chosen
            .and_then(|i| self.list.get(i))
            .is_some_and(|a| self.default_id.as_deref() == Some(a.id.as_str()))
    }
}

impl FileManager {
    pub(crate) fn apply_props_tab(&mut self, msg: PropsMsg) -> Task<Msg> {
        let Some(props) = &mut self.properties else {
            return Task::none();
        };
        match msg {
            PropsMsg::Enclosed(on) => {
                if let Some(enclosed) = &mut props.enclosed {
                    *enclosed = on;
                }
            }
            PropsMsg::Page(page) => {
                props.page = page;
                let Some(file) = &props.file else {
                    return Task::none();
                };
                match page {
                    PropsPage::OpenWith if props.apps.is_none() => {
                        let apps = Apps::load(file.mime.as_deref());
                        let icons = crate::openwith::find_icons(crate::openwith::app_icons(&apps.list));
                        props.apps = Some(apps);
                        return icons;
                    }
                    PropsPage::Checksum => return props.checksum.start(file),
                    _ => {}
                }
            }
            PropsMsg::Algorithm(algorithm) => {
                let checksum = &mut props.checksum;
                if checksum.algorithm != algorithm {
                    checksum.cancel.cancel();
                    checksum.running = None;
                    checksum.algorithm = algorithm;
                }
                if let Some(file) = &props.file {
                    return checksum.start(file);
                }
            }
            PropsMsg::CancelChecksum => {
                props.checksum.cancel.cancel();
                props.checksum.running = None;
                props.checksum.error = Some(tr("Cancelled").to_owned());
            }
            PropsMsg::ChecksumProgress { token, done } => {
                if let Some(running) = props.checksum.running.as_mut().filter(|r| r.token == token) {
                    running.done = done;
                }
            }
            PropsMsg::ChecksumDone {
                token,
                algorithm,
                result,
            } => {
                let checksum = &mut props.checksum;
                if checksum.running.as_ref().is_none_or(|r| r.token != token) {
                    return Task::none();
                }
                checksum.running = None;
                match result {
                    Ok(digest) => {
                        if let Some(cell) = checksum.digests.get_mut(slot(algorithm)) {
                            *cell = Some(digest);
                        }
                    }
                    Err(e) => checksum.error = Some(e),
                }
            }
            PropsMsg::Compare(text) => props.checksum.compare = text,
            PropsMsg::CopyChecksum => {
                if let Some(digest) = props.checksum.digest() {
                    self.status_note = Some(crate::i18n::trf(
                        "{checksum} copied",
                        &[("checksum", props.checksum.algorithm.label())],
                    ));
                    return Task::copy_to_clipboard(digest.to_owned());
                }
            }
            PropsMsg::App(index) => {
                if let Some(apps) = &mut props.apps {
                    apps.chosen = Some(index).filter(|i| *i < apps.list.len());
                }
            }
            PropsMsg::SetDefault => {
                let (Some(apps), Some(mime)) = (&mut props.apps, props.file.as_ref().and_then(|f| f.mime.clone()))
                else {
                    return Task::none();
                };
                let Some((id, name)) = apps
                    .chosen
                    .and_then(|i| apps.list.get(i))
                    .map(|a| (a.id.clone(), a.name.clone()))
                else {
                    return Task::none();
                };
                match default_app::set_default(&mime, &id) {
                    Ok(()) => {
                        self.status_note = Some(crate::i18n::trf(
                            "{app} opens {mime} files now",
                            &[("app", &name), ("mime", &mime)],
                        ));
                        apps.default_id = Some(id);
                    }
                    Err(e) => {
                        self.error = Some(crate::i18n::trf(
                            "Could not save the default application: {error}",
                            &[("error", &e.to_string())],
                        ));
                    }
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_checksum_matches_regardless_of_case_and_file_name() {
        let digest = "ab12";
        assert_eq!(same_digest(digest, "AB12"), Some(true));
        assert_eq!(same_digest(digest, "  ab12  notes.txt\n"), Some(true));
        assert_eq!(same_digest(digest, "ab13"), Some(false));
        assert_eq!(same_digest(digest, "   "), None);
    }
}
