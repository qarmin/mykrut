//! The menu of a tab label (Nautilus, Nemo, browsers): new tab, move, close others or those to the right.

use zelazo::{app::Task, widgets::MenuItem};

use crate::{
    i18n::tr,
    menu::Action,
    model::{FileManager, MenuState, Msg},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabCommand {
    New,
    MoveLeft,
    MoveRight,
    CloseOthers,
    CloseRight,
    Close,
}

impl TabCommand {
    pub(crate) fn item(self) -> MenuItem {
        match self {
            Self::New => MenuItem::new(tr("New tab")).shortcut("Ctrl+T"),
            Self::MoveLeft => MenuItem::new(tr("Move tab left")).divided(),
            Self::MoveRight => MenuItem::new(tr("Move tab right")),
            Self::CloseOthers => MenuItem::new(tr("Close other tabs")).divided(),
            Self::CloseRight => MenuItem::new(tr("Close tabs to the right")),
            Self::Close => MenuItem::new(tr("Close tab")).shortcut("Ctrl+W"),
        }
    }
}

/// The commands that make sense for the tab at `index` of `count`.
fn commands(index: usize, count: usize) -> Vec<TabCommand> {
    let mut commands = vec![TabCommand::New];
    if index > 0 {
        commands.push(TabCommand::MoveLeft);
    }
    if index + 1 < count {
        commands.push(TabCommand::MoveRight);
    }
    commands.push(TabCommand::CloseOthers);
    if index + 1 < count {
        commands.push(TabCommand::CloseRight);
    }
    commands.push(TabCommand::Close);
    commands
}

impl FileManager {
    pub(crate) fn open_tab_menu(&mut self, x: f32, y: f32, index: usize) {
        let Ok(tab) = u16::try_from(index) else {
            return;
        };
        if index >= self.tabs.len() {
            return;
        }
        self.menu = Some(MenuState {
            at: (x, y),
            actions: commands(index, self.tabs.len())
                .into_iter()
                .map(|command| Action::Tab(command, tab))
                .collect(),
            ..MenuState::default()
        });
    }

    pub(crate) fn tab_command(&mut self, command: TabCommand, index: usize) -> Task<Msg> {
        if index >= self.tabs.len() {
            return Task::none();
        }
        match command {
            TabCommand::New => {
                self.set_active(index);
                return self.apply(Msg::NewTab);
            }
            TabCommand::MoveLeft => self.move_tab(index, index.saturating_sub(1)),
            TabCommand::MoveRight => self.move_tab(index, index + 1),
            TabCommand::CloseOthers => {
                let keep = self.tabs.get(index).map(|t| t.id);
                for i in (0..self.tabs.len()).rev() {
                    if self.tabs.get(i).map(|t| t.id) != keep {
                        self.close_tab(i);
                    }
                }
            }
            TabCommand::CloseRight => {
                for i in (index + 1..self.tabs.len()).rev() {
                    self.close_tab(i);
                }
            }
            TabCommand::Close => self.close_tab(index),
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_and_last_tabs_offer_no_move_past_the_end() {
        assert!(!commands(0, 3).contains(&TabCommand::MoveLeft));
        assert!(!commands(2, 3).contains(&TabCommand::MoveRight));
        assert!(!commands(2, 3).contains(&TabCommand::CloseRight));
        assert!(commands(1, 3).contains(&TabCommand::CloseRight));
    }
}
