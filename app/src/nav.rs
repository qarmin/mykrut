use zelazo_app::{Key, Modifiers, Task};

use crate::model::{FileManager, Msg};
use crate::tab::Step;

impl FileManager {
    pub(crate) fn shortcut(&mut self, key: Key, modifiers: Modifiers, page: usize) -> Task<Msg> {
        if self.dialog.is_some() || self.transfer.is_some() {
            return Task::none();
        }
        let extend = modifiers.shift;
        match (key, modifiers.ctrl) {
            (Key::Delete, _) if modifiers.shift => self.apply(Msg::AskDelete),
            (Key::Delete, false) => self.trash_selected(),
            (Key::F(2), _) => self.apply(Msg::StartRename),
            (Key::F(5), _) => self.tab_mut().load(),
            (Key::Enter, false) => self.open_selected(),
            (Key::Backspace, false) => self.apply(Msg::Up),
            (Key::Up, false) => self.step(Step::Up, extend),
            (Key::Down, false) => self.step(Step::Down, extend),
            (Key::Home, false) => self.step(Step::First, extend),
            (Key::End, false) => self.step(Step::Last, extend),
            (Key::PageUp, false) => self.step(Step::PageUp(page), extend),
            (Key::PageDown, false) => self.step(Step::PageDown(page), extend),
            (Key::Up, true) => {
                self.tab_mut().move_cursor(Step::Up);
                Task::none()
            }
            (Key::Down, true) => {
                self.tab_mut().move_cursor(Step::Down);
                Task::none()
            }
            (Key::Space, true) => {
                let tab = self.tab_mut();
                if let Some(row) = tab.cursor {
                    tab.select_row(row, Modifiers::CTRL);
                }
                Task::none()
            }
            (Key::Escape, _) => {
                self.menu = None;
                let tab = self.tab_mut();
                tab.editing_path = false;
                tab.selected.clear();
                Task::none()
            }
            (Key::Char('a'), true) => self.apply(Msg::SelectAll),
            (Key::Char('c'), true) => self.apply(Msg::Copy),
            (Key::Char('x'), true) => self.apply(Msg::Cut),
            (Key::Char('v'), true) => self.apply(Msg::Paste),
            (Key::Char('h'), true) => self.apply(Msg::ShowHidden(!self.show_hidden)),
            (Key::Char('l'), true) => self.apply(Msg::EditPath),
            (Key::Char('t'), true) => self.apply(Msg::NewTab),
            (Key::Char('w'), true) => self.apply(Msg::CloseTab(self.active)),
            (Key::Tab, true) => self.apply(Msg::CycleTab(!modifiers.shift)),
            (Key::Char('n'), true) if modifiers.shift => self.apply(Msg::StartNewFolder),
            (Key::Char(c), false) if !c.is_control() => {
                self.tab_mut().type_ahead(c);
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn step(&mut self, step: Step, extend: bool) -> Task<Msg> {
        self.tab_mut().step(step, extend);
        Task::none()
    }
}
