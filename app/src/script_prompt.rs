//! What opening an executable text file does: ask (the Nautilus and Nemo default), run it or show it as a document.
//! Binaries still run directly.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use zelazo::{
    app::{Element, Task, ViewCx},
    widgets::{button, dialog_with_width, muted},
};

use crate::{
    dialog_fit::dismissable,
    i18n::{tr, trf},
    model::{Dialog, FileManager, Msg},
    spawn::{Runnable, StartError},
};

/// Room for four buttons in the longer words of Polish.
const DIALOG_WIDTH: f32 = 480.0;

/// The setting, stored in the settings file as its index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScriptAction {
    #[default]
    Ask,
    Run,
    Open,
}

impl ScriptAction {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Run, Self::Open];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => tr("Ask"),
            Self::Run => tr("Run"),
            Self::Open => tr("Open as text"),
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|a| *a == self).map_or(0, |i| i as u8)
    }
}

/// A button of the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptChoice {
    Run,
    RunInTerminal,
    Open,
}

/// Why there is nothing to hand to an application: it would only say that no application opens it.
fn nothing_there(path: &Path) -> Option<String> {
    let missing = std::fs::metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound);
    if !missing {
        return None;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Some(match std::fs::read_link(path) {
        Ok(target) => trf(
            "The link {name} is broken: there is nothing at {target}",
            &[("name", &name), ("target", &target.to_string_lossy())],
        ),
        Err(_) => trf("{name} no longer exists", &[("name", &name)]),
    })
}

impl FileManager {
    /// Opens a file the user activated; an executable script follows the setting instead of running unasked.
    pub(crate) fn open_file(&mut self, path: &Path) {
        if let Some(why) = nothing_there(path) {
            self.error = Some(why);
            return;
        }
        match (crate::spawn::runnable(path), self.behavior.scripts) {
            (Some(Runnable::Script), ScriptAction::Ask) => {
                self.start_dialog(Dialog::RunScript(path.to_path_buf()), String::new());
            }
            (Some(Runnable::Script), ScriptAction::Open) | (None, _) => self.open_default(path),
            (Some(_), _) => self.started(crate::spawn::run_executable(path)),
        }
    }

    /// Several files opened at once never run a script unasked: with Ask, scripts are shown as documents.
    pub(crate) fn open_files(&mut self, paths: &[PathBuf]) {
        for path in paths {
            let script = crate::spawn::runnable(path) == Some(Runnable::Script);
            match self.behavior.scripts {
                ScriptAction::Ask if script => self.open_default(path),
                _ => self.open_file(path),
            }
        }
    }

    fn open_default(&mut self, path: &Path) {
        let (inbox, name) = (
            self.inbox.clone(),
            path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        );
        let failed = move || inbox.send(Msg::NothingOpens(name));
        self.started(crate::spawn::open_default(path, failed));
    }

    /// Says so in the window when a program did not start.
    pub(crate) fn started(&mut self, result: Result<(), StartError>) {
        if let Err(e) = result {
            self.error = Some(trf("Could not start the application: {error}", &[("error", &e.text())]));
        }
    }

    /// The same for a script or an action known by its name, whose start is told as well.
    pub(crate) fn started_named(&mut self, result: Result<(), StartError>, name: &str) {
        match result {
            Ok(()) => self.status_note = Some(trf("Started {app}", &[("app", name)])),
            Err(StartError::MockMode) => self.status_note = Some(trf("Could not start {app}", &[("app", name)])),
            Err(e) => {
                let error = e.text();
                self.error = Some(trf(
                    "Could not start {app}: {error}",
                    &[("app", name), ("error", &error)],
                ));
            }
        }
    }

    pub(crate) fn apply_script(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::SetScriptAction(action) => {
                self.behavior.scripts = action;
                self.persist();
            }
            Msg::RunScript(choice) => {
                let Some(Dialog::RunScript(path)) = self.dialog.take() else {
                    return Task::none();
                };
                match choice {
                    ScriptChoice::Run => self.started(crate::spawn::run_executable(&path)),
                    ScriptChoice::RunInTerminal => self.started(crate::spawn::run_in_terminal(&path)),
                    ScriptChoice::Open => self.open_default(&path),
                }
            }
            Msg::NothingOpens(ref name) => {
                self.error = Some(trf("No application could open {name}", &[("name", name)]));
            }
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn script_dialog(cx: &ViewCx, path: &Path) -> Element<Msg> {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let text = trf(
            "\"{name}\" is an executable text file. Run it, or show its contents?",
            &[("name", &name)],
        );
        cx.focus_on_show("script-open");
        let buttons = crate::dialogs::footer(
            cx,
            "dialog-buttons",
            [
                button(cx, "dialog-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::DialogCancel),
                button(cx, "script-open", tr("Display"))
                    .secondary()
                    .on_press(Msg::RunScript(ScriptChoice::Open)),
                button(cx, "script-terminal", tr("Run in Terminal"))
                    .secondary()
                    .on_press(Msg::RunScript(ScriptChoice::RunInTerminal)),
                button(cx, "dialog-ok", tr("Run"))
                    .primary()
                    .on_press(Msg::RunScript(ScriptChoice::Run)),
            ],
        );
        dismissable(
            dialog_with_width(
                cx,
                "dialog",
                tr("Run executable text file?"),
                DIALOG_WIDTH,
                [muted("dialog-text", text), buttons],
            ),
            Msg::DialogCancel,
        )
    }
}
