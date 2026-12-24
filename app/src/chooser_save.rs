//! The save mode of the chooser (`--choose save [--save-name NAME]`): a name field in the bar; Save hands over the
//! folder shown joined with the name, enters a folder of that name, and wants a second Save before it names a file
//! that is already there, like the GTK save dialog.

use std::path::Path;

use zelazo::{
    app::{Element, Task, ViewCx},
    widgets::{ElementExt, error_text, muted, text_input},
};

use crate::{
    dialogs::NameHint,
    i18n::tr,
    model::{FileManager, Msg},
    text_fields::FieldMenu,
};

pub const CHOOSER_NAME: &str = "chooser-name";
pub const CHOOSER_NOTE: &str = "chooser-note";

impl FileManager {
    fn save_hint(&self) -> Option<NameHint> {
        let name = self.chooser.as_ref()?.name.trim();
        let tab = self.tab();
        NameHint::of(name, |name| {
            tab.all
                .iter()
                .find(|e| e.name() == name && e.path.parent() == Some(tab.current.as_path()))
                .map(mykrut_core::FileEntry::is_dir)
        })
    }

    /// Save can be pressed: a name is typed that the file system can take.
    pub(crate) fn save_ready(&self) -> bool {
        self.chooser.as_ref().is_some_and(|c| !c.name.trim().is_empty())
            && !matches!(
                self.save_hint(),
                Some(NameHint::Slash | NameHint::Reserved | NameHint::TooLong)
            )
    }

    pub(crate) fn save_accept(&mut self) -> Task<Msg> {
        if !self.save_ready() {
            return Task::none();
        }
        let hint = self.save_hint();
        let name = self
            .chooser
            .as_ref()
            .map_or_else(String::new, |c| c.name.trim().to_owned());
        let path = self.tab().current.join(name);
        let Some(chooser) = self.chooser.as_mut() else {
            return Task::none();
        };
        match hint {
            Some(NameHint::Exists(true)) => {
                chooser.name.clear();
                chooser.replace = None;
                self.tab_mut().navigate(path, true)
            }
            Some(NameHint::Exists(false)) if chooser.replace.as_ref() != Some(&path) => {
                chooser.replace = Some(path);
                Task::none()
            }
            _ => self.choose(vec![path]),
        }
    }

    pub(crate) fn save_name_edited(&mut self, text: &str) {
        if let Some(chooser) = self.chooser.as_mut() {
            text.clone_into(&mut chooser.name);
            chooser.replace = None;
        }
    }

    /// A file opened while saving lends its name, the way a click on a file fills the name of the GTK save dialog.
    pub(crate) fn save_take_name(&mut self, path: &Path) {
        if let Some(chooser) = self.chooser.as_mut()
            && let Some(name) = path.file_name()
        {
            chooser.name = name.to_string_lossy().into_owned();
            chooser.replace = None;
        }
    }

    /// A click on one file (or a step onto it with the keys) in a save chooser takes its name into the field, like the GTK save dialog.
    pub(crate) fn save_follow_selection(&mut self) {
        if self
            .chooser
            .as_ref()
            .is_none_or(|c| c.mode != crate::chooser::ChooseMode::Save)
        {
            return;
        }
        let file = match self.tab().selected_entries().as_slice() {
            [only] if !only.is_dir() => only.path.clone(),
            _ => return,
        };
        self.save_take_name(&file);
    }

    /// The name field and, when there is something to say about the name, a note after it.
    pub(crate) fn save_fields(&self, cx: &ViewCx) -> (Element<Msg>, Option<Element<Msg>>) {
        let name = self.chooser.as_ref().map_or_else(String::new, |c| c.name.clone());
        let field = text_input(cx, CHOOSER_NAME, tr("Name"), name)
            .build()
            .with_menu(cx)
            .on_input(Msg::ChooserName)
            .on_submit(|_| Msg::ChooserAccept);
        let armed = self.chooser.as_ref().is_some_and(|c| c.replace.is_some());
        let note = if armed {
            Some(error_text(
                CHOOSER_NOTE,
                tr("A file with that name already exists. Save again to replace it."),
            ))
        } else {
            self.save_hint().map(|hint| muted(CHOOSER_NOTE, hint.text().to_owned()))
        };
        (field, note)
    }
}
