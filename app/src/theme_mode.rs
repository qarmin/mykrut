//! The theme setting: dark, light, or following the desktop's dark mode, optionally in the desktop's accent color.

use std::str::FromStr;

use zelazo::{app::Task, theme::ThemeChoice};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    settings_ui::theme_for,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Light or dark as the desktop prefers (the XDG portal's `color-scheme`); dark while it has not said.
    System,
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => tr("System"),
            Self::Dark => tr("Dark"),
            Self::Light => tr("Light"),
        }
    }
}

impl FromStr for ThemeMode {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text {
            "system" => Ok(Self::System),
            "dark" => Ok(Self::Dark),
            "light" => Ok(Self::Light),
            _ => Err(()),
        }
    }
}

impl ThemeMode {
    pub const fn of(follow_system: bool, dark: bool) -> Self {
        match (follow_system, dark) {
            (true, _) => Self::System,
            (false, true) => Self::Dark,
            (false, false) => Self::Light,
        }
    }
}

impl FileManager {
    pub(crate) fn theme_mode(&self) -> ThemeMode {
        ThemeMode::of(self.follow_system_theme, self.dark_theme)
    }

    pub(crate) fn theme_choice(&self) -> ThemeChoice {
        let scale = self.text_scale();
        let choice = match self.theme_mode() {
            ThemeMode::System => {
                ThemeChoice::system(theme_for(self.look, false, scale), theme_for(self.look, true, scale))
            }
            mode => ThemeChoice::from(theme_for(self.look, mode == ThemeMode::Dark, scale)),
        };
        if self.system_accent {
            choice.following_accent()
        } else {
            choice
        }
    }

    pub(crate) fn theme_task(&self) -> Task<Msg> {
        Task::set_theme_choice(self.theme_choice())
    }

    pub(crate) fn set_theme_mode(&mut self, mode: ThemeMode) -> Task<Msg> {
        self.follow_system_theme = mode == ThemeMode::System;
        // The system mode keeps the last fixed choice, so switching back restores it.
        if mode != ThemeMode::System {
            self.dark_theme = mode == ThemeMode::Dark;
        }
        self.persist();
        self.theme_task()
    }
}
