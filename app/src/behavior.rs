//! Preferences of how items open and how a folder is ordered, and the click that opens in single-click mode.

use zelazo::{app::Task, widgets::DropdownState};

use crate::{
    grid_caption::GridCaption,
    listing::Shown,
    model::{FileManager, Msg},
    path_bar::PATH_FIELD,
    text_fields::focus_at_end,
};

/// Typed in a folder, these open the location field with the path started, like GTK file choosers and Nautilus.
const PATH_STARTS: [char; 2] = ['/', '~'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    /// A plain click opens an item (Nemo and cosmic-files option); Ctrl and Shift clicks still only select.
    pub single_click: bool,
    pub folders_first: bool,
    pub scripts: crate::script_prompt::ScriptAction,
    pub typing: Typing,
    /// Folders in the list view can be expanded in place (Nautilus' "Expandable folders", Nemo).
    pub expandable: bool,
    pub grid_caption: crate::grid_caption::GridCaption,
    pub date_format: crate::date_format::DateFormat,
    pub restore_tabs: bool,
    /// Answers "Show in folder" of other programs.
    pub answer_show: bool,
}

/// What a letter typed in a folder does: jump to a matching name (Nemo, cosmic-files) or start a search (Nautilus).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Typing {
    #[default]
    FindName,
    StartSearch,
}

impl Typing {
    pub const ALL: [Self; 2] = [Self::FindName, Self::StartSearch];

    pub fn label(self) -> &'static str {
        match self {
            Self::FindName => crate::i18n::tr("Selects a matching name"),
            Self::StartSearch => crate::i18n::tr("Starts a search"),
        }
    }

    pub fn from_index(index: u8) -> Self {
        Self::ALL.get(usize::from(index)).copied().unwrap_or_default()
    }

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|t| *t == self).map_or(0, |i| i as u8)
    }
}

impl Behavior {
    pub fn from_settings(settings: &crate::settings::PersistedSettings) -> Self {
        Self {
            single_click: settings.single_click,
            folders_first: settings.folders_first,
            scripts: crate::script_prompt::ScriptAction::from_index(settings.executable_scripts),
            typing: Typing::from_index(settings.typing),
            expandable: settings.expandable_folders,
            grid_caption: crate::grid_caption::GridCaption::from_index(settings.grid_caption),
            date_format: crate::date_format::DateFormat::from_index(settings.date_format),
            restore_tabs: settings.restore_tabs,
            answer_show: settings.answer_show,
        }
    }
}

impl FileManager {
    pub fn shown(&self) -> Shown {
        Shown {
            hidden: self.show_hidden,
            folders_first: self.behavior.folders_first,
            starred: Some(std::sync::Arc::new(self.starred.paths().into_iter().collect())),
            pinned: Some(std::sync::Arc::new(self.pinned.paths().into_iter().collect())),
            origins: None,
            folder_items: Some(self.dir_counts.known()),
            only: self.chooser.as_ref().and_then(|c| c.filter.clone()),
        }
    }

    pub(crate) fn apply_behavior(&mut self, msg: &Msg) -> Task<Msg> {
        match *msg {
            Msg::SetTyping(typing) => {
                self.behavior.typing = typing;
                self.persist();
            }
            Msg::SetGridCaption(caption) => {
                self.behavior.grid_caption = caption;
                self.persist();
            }
            Msg::GridCaptionMenu(input) => {
                let mut menu = DropdownState {
                    open: self.caption_menu,
                    selected: Some(usize::from(self.behavior.grid_caption.index())),
                    disabled: false,
                };
                if let Some(picked) = menu.apply(input) {
                    self.behavior.grid_caption = GridCaption::ALL.get(picked).copied().unwrap_or_default();
                    self.persist();
                }
                self.caption_menu = menu.open;
            }
            Msg::SetDateFormat(format) => {
                self.behavior.date_format = format;
                self.persist();
            }
            Msg::SetExpandable(on) => {
                self.behavior.expandable = on;
                if !on {
                    let shown = self.shown();
                    for tab in &mut self.tabs {
                        let folders = std::mem::take(&mut tab.expanded);
                        for folder in folders {
                            tab.expanded.push(folder.clone());
                            tab.collapse(&folder, &shown);
                        }
                    }
                }
                self.persist();
            }
            Msg::SetRestoreTabs(on) => self.set_restore_tabs(on),
            Msg::SetAnswerShow(on) => {
                self.behavior.answer_show = on;
                self.persist();
                self.start_show_service();
            }
            Msg::RestoreSession => return self.restore_session(),
            Msg::SetSingleClick(on) => {
                self.behavior.single_click = on;
                self.persist();
            }
            Msg::SetFoldersFirst(on) => {
                self.behavior.folders_first = on;
                self.rebuild_all();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::RowClick(row) => {
                self.click_ended(row);
                if self.behavior.single_click && std::mem::take(&mut self.plain_press) {
                    return self.open_entry(row);
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// A printable key pressed over the files.
    pub(crate) fn typed(&mut self, c: char) -> Task<Msg> {
        let tab = self.tab();
        if PATH_STARTS.contains(&c) && tab.search.is_none() && !tab.typing_ahead() {
            self.show_path_field();
            let edited = self.apply(Msg::PathEdited(c.to_string()));
            return Task::batch([edited, focus_at_end(PATH_FIELD.to_owned(), &c.to_string())]);
        }
        let in_collection = self.collection().is_some();
        if self.behavior.typing == Typing::FindName || in_collection {
            self.tab_mut().type_ahead(c);
            return crate::type_ahead::hide_later();
        }
        let mut query = self
            .tab()
            .search
            .as_ref()
            .map_or_else(String::new, |s| s.criteria.query.clone());
        query.push(c);
        self.show_search();
        let focus = focus_at_end(self.search_field(), &query);
        Task::batch([self.apply(Msg::SearchEdited(query)), focus])
    }
}
