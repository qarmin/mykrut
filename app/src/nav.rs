use zelazo::{
    app::{Key, Modifiers, Task},
    widgets::MenuBarInput,
};

use crate::{
    model::{FileManager, Msg},
    tab::{Step, ViewMode},
};

/// What the view tells the keyboard handler about the visible list: a page of items and the items per row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nav {
    pub page: usize,
    pub cols: usize,
}

impl FileManager {
    /// A key pressed while a menu opened with the mouse is there and nothing in it has the focus yet: it is meant for
    /// the menu, never for the files under it.
    fn menu_key(&mut self, key: Key) -> Task<Msg> {
        match (key, self.menu_bar_state.open) {
            (Key::Escape, _) => {
                self.menu = None;
                self.menu_bar_state.open = None;
                Task::none()
            }
            (Key::Left | Key::Right, Some(_)) => self.apply_menu_bar(MenuBarInput::Step {
                forward: key == Key::Right,
            }),
            (Key::Down | Key::Up, Some(menu)) => Task::focus(self.first_bar_item(menu)),
            (Key::Down | Key::Up, None) => Task::focus(crate::key_menu::FIRST_ITEM),
            _ => Task::none(),
        }
    }

    pub(crate) fn shortcut(&mut self, key: Key, modifiers: Modifiers, nav: Nav) -> Task<Msg> {
        if self.drag_files {
            if key == Key::Escape {
                self.cancel_file_drag();
            }
            return Task::none();
        }
        if self.preview.is_some() {
            if matches!(key, Key::Space | Key::Escape) {
                self.preview = None;
            }
            return match key {
                Key::Left | Key::Up => self.apply(Msg::StepPreview(true)),
                Key::Right | Key::Down => self.apply(Msg::StepPreview(false)),
                _ => Task::none(),
            };
        }
        if self.folder_pick.is_some() && self.conflicting().is_none() {
            return self.pick_key(key, modifiers);
        }
        if self.dialog.is_some()
            || self.conflicting().is_some()
            || self.properties.is_some()
            || self.settings_open
            || self.open_with.is_some()
        {
            if key == Key::Escape {
                if self.dialog.take() == Some(crate::model::Dialog::ConfirmLeave) {
                    return Task::none();
                }
                self.properties = None;
                self.settings_open = false;
                self.open_with = None;
                return match self.conflicting().map(|t| t.id) {
                    Some(id) => self.apply(Msg::TransferCancel(id)),
                    None => Task::none(),
                };
            }
            return Task::none();
        }
        if self.menu_bar_state.open.is_some() || self.menu.is_some() {
            return self.menu_key(key);
        }
        if let Some(command) = self.keymap.command(zelazo::app::KeyChord::new(key, modifiers)) {
            let msg = command.msg(self);
            return self.apply(msg);
        }
        if self.tab().typing_ahead() && modifiers == Modifiers::NONE {
            match key {
                Key::Space => return self.typed(' '),
                Key::Backspace => return self.untype(),
                Key::Escape => {
                    self.type_ahead_done();
                    return Task::none();
                }
                _ => {}
            }
        }
        let extend = modifiers.shift;
        let page = nav.page;
        let cols = nav.cols;
        let grid = self.tab().mode.is_cells();
        if modifiers.alt && !modifiers.ctrl {
            return match key {
                Key::Left => self.apply(Msg::Back),
                Key::Right => self.apply(Msg::Forward),
                Key::Up => self.apply(Msg::Up),
                Key::Down => self.open_selected(),
                Key::Home => self.apply(Msg::Home),
                Key::Enter => self.apply(Msg::ShowProperties),
                Key::Char(c @ '1'..='9') => self.apply(Msg::SelectTab(c as usize - '1' as usize)),
                Key::Char(letter) => match crate::menu_bar_ui::menu_of_letter(letter) {
                    Some(menu) => self.open_bar_menu(menu),
                    None => Task::none(),
                },
                _ => Task::none(),
            };
        }
        match (key, modifiers.ctrl) {
            (Key::Delete, _) if modifiers.shift => self.apply(Msg::AskDelete),
            (Key::Delete, false) => self.trash_selected(),
            (Key::F(2), _) => self.apply(Msg::StartRename),
            (Key::F(5), _) if modifiers.shift => self.apply(Msg::ToOtherPane(false)),
            (Key::F(6), _) if modifiers.shift => self.apply(Msg::ToOtherPane(true)),
            (Key::F(6), _) => self.apply(Msg::OtherPane),
            (Key::F(5), _) | (Key::Char('r'), true) => self.apply(Msg::Refresh),
            (Key::F(9), _) => self.apply(Msg::ToggleSidebar),
            (Key::F(10), _) if modifiers.shift => self.open_key_menu(),
            (Key::F(10), _) => self.open_bar_menu(0),
            (Key::ContextMenu, _) => self.open_key_menu(),
            (Key::Char('m'), true) => self.apply(Msg::MakeLink),
            (Key::Char('q'), true) => self.apply(Msg::Quit),
            (Key::PageUp, true) if modifiers.shift => self.apply(Msg::MoveTab {
                from: self.active,
                to: self.active.saturating_sub(1),
            }),
            (Key::PageDown, true) if modifiers.shift => self.apply(Msg::MoveTab {
                from: self.active,
                to: self.active + 1,
            }),
            (Key::PageUp, true) => self.apply(Msg::CycleTab(false)),
            (Key::PageDown, true) => self.apply(Msg::CycleTab(true)),
            (Key::Enter, false) if modifiers.shift && !self.selected_folders().is_empty() => {
                self.apply(Msg::OpenInNewWindow)
            }
            (Key::Enter, false) => self.open_selected(),
            (Key::Enter, true) => self.apply(Msg::OpenInNewTab),
            (Key::Backspace, false) => self.apply(Msg::Up),
            (Key::Up, false) => self.step(Step::Up, extend, cols),
            (Key::Down, false) => self.step(Step::Down, extend, cols),
            (Key::Home, false) => self.step(Step::First, extend, cols),
            (Key::End, false) => self.step(Step::Last, extend, cols),
            (Key::PageUp, false) => self.step(Step::PageUp(page), extend, cols),
            (Key::PageDown, false) => self.step(Step::PageDown(page), extend, cols),
            (Key::Right, false) if !grid && self.behavior.expandable => self.expand_by_key(true),
            (Key::Left, false) if !grid && self.behavior.expandable => self.expand_by_key(false),
            (Key::Left, false) if grid => self.step(Step::Left, extend, cols),
            (Key::Right, false) if grid => self.step(Step::Right, extend, cols),
            (Key::Char('+' | '='), true) => self.apply(Msg::Zoom(16)),
            (Key::Char('-'), true) => self.apply(Msg::Zoom(-16)),
            (Key::Char('0'), true) => self.apply(Msg::ZoomReset),
            (Key::Char('g'), true) => self.apply(Msg::ToggleView),
            (Key::Up, true) => {
                self.tab_mut().move_cursor(Step::Up, cols);
                Task::none()
            }
            (Key::Down, true) => {
                self.tab_mut().move_cursor(Step::Down, cols);
                Task::none()
            }
            (Key::Space, true) => {
                let tab = self.tab_mut();
                if let Some(row) = tab.cursor {
                    tab.select_row(row, Modifiers::CTRL);
                }
                Task::none()
            }
            (Key::Space, false) if !modifiers.shift => self.apply(Msg::TogglePreview),
            (Key::Char('f'), true) => self.apply(Msg::SearchOpen),
            (Key::Escape, _) if self.tab().search.is_some() => self.apply(Msg::SearchClose),
            (Key::Escape, _) if self.chooser.is_some() && self.tab().selected.is_empty() && self.menu.is_none() => {
                self.apply(Msg::ChooserCancel)
            }
            (Key::Escape, _) if self.tab().editing_path => {
                self.tab_mut().editing_path = false;
                Task::none()
            }
            (Key::Escape, _) => {
                self.menu = None;
                self.tab_mut().selected.clear();
                Task::none()
            }
            (Key::Char('z'), true) if modifiers.shift => self.apply(Msg::Redo),
            (Key::Char('z'), true) => self.apply(Msg::Undo),
            (Key::Char('y'), true) => self.apply(Msg::Redo),
            (Key::Char('a'), true) => self.apply(Msg::SelectAll),
            (Key::Char('c'), true) if modifiers.shift => self.apply(Msg::CopyPath),
            (Key::Char('c'), true) => self.apply(Msg::Copy),
            (Key::Char('x'), true) => self.apply(Msg::Cut),
            (Key::Char('v'), true) => self.apply(Msg::Paste),
            (Key::Char('h'), true) => self.apply(Msg::ShowHidden(!self.show_hidden)),
            (Key::Char(','), true) => self.apply(Msg::OpenSettings),
            (Key::Char('i'), true) if modifiers.shift => self.apply(Msg::InvertSelection),
            (Key::Char('i'), true) => self.apply(Msg::ShowProperties),
            (Key::Char('s'), true) => self.apply(Msg::StartSelectPattern),
            (Key::Char('l'), true) => self.apply(Msg::EditPath),
            (Key::Char('d'), true) => self.apply(Msg::AddBookmark),
            (Key::F(3), _) => self.apply(Msg::ToggleSplit),
            (Key::F(11), _) => self.apply(Msg::ToggleDetails),
            (Key::F(1), _) | (Key::Char('?'), true) => {
                self.apply(Msg::OpenSettingsAt(crate::settings_ui::SettingsPage::Shortcuts))
            }
            (Key::Char('t'), true) if modifiers.shift => self.apply(Msg::ReopenTab),
            (Key::Char('t'), true) => self.apply(Msg::NewTab),
            (Key::Char('w'), true) => self.apply(Msg::CloseTab(self.active)),
            (Key::Char('1'), true) if !modifiers.shift => self.apply(Msg::SetViewMode(ViewMode::Grid)),
            (Key::Char('2'), true) if !modifiers.shift => self.apply(Msg::SetViewMode(ViewMode::List)),
            (Key::Char('3'), true) if !modifiers.shift => self.apply(Msg::SetViewMode(ViewMode::Compact)),
            (Key::Tab, true) => self.apply(Msg::CycleTab(!modifiers.shift)),
            (Key::Char('n'), true) if !modifiers.shift => self.apply(Msg::OpenInNewWindow),
            (Key::Char('n'), true) if modifiers.shift => self.apply(Msg::StartNewFolder),
            (Key::Char(c), false) if !c.is_control() => self.typed(c),
            _ => Task::none(),
        }
    }

    fn step(&mut self, step: Step, extend: bool, cols: usize) -> Task<Msg> {
        self.tab_mut().step(step, extend, cols);
        self.save_follow_selection();
        Task::none()
    }
}
