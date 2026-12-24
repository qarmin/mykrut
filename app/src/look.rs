//! The style of the window: a set of colors, each with a dark and a light side picked by the theme mode.

use zelazo::{app::Task, theme::Theme};

use crate::{
    folder_color::FolderColor,
    i18n::tr,
    model::{FileManager, Msg},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// Grays with a touch of blue under a clear blue accent.
    #[default]
    Mykrut,
    /// Neutral grays with green accents, like Nemo under Linux Mint.
    Mint,
    Neon,
    Contrast,
}

impl Look {
    pub const ALL: [Self; 4] = [Self::Mykrut, Self::Mint, Self::Neon, Self::Contrast];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mykrut => tr("Standard"),
            Self::Mint => tr("Mint"),
            Self::Neon => tr("Neon"),
            Self::Contrast => tr("High contrast"),
        }
    }

    /// Its name in the settings file and on the command line.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mykrut => "mykrut",
            Self::Mint => "mint",
            Self::Neon => "neon",
            Self::Contrast => "high-contrast",
        }
    }

    /// The built-in theme that gives the corners, the shadows and the colors of warnings.
    pub fn base(self, dark: bool) -> Theme {
        match (self, dark) {
            (Self::Neon, true) => Theme::neon(),
            (Self::Contrast, true) => Theme::high_contrast(),
            (_, true) => Theme::dark(),
            (_, false) => Theme::light(),
        }
    }

    /// The color of folders nobody gave a color to; `None` leaves the bundled icons as they are.
    pub const fn folder_color(self) -> Option<FolderColor> {
        match self {
            Self::Mint => Some(FolderColor::Green),
            Self::Neon => Some(FolderColor::Teal),
            Self::Mykrut | Self::Contrast => None,
        }
    }

    /// The focus ring of the built-in theme has a color of its own, told apart from the accent.
    pub const fn keeps_focus_ring(self, dark: bool) -> bool {
        dark && matches!(self, Self::Neon | Self::Contrast)
    }
}

impl std::str::FromStr for Look {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        Self::ALL.into_iter().find(|look| look.name() == text).ok_or(())
    }
}

impl FileManager {
    pub(crate) fn set_look(&mut self, look: Look) -> Task<Msg> {
        self.look = look;
        crate::icons::set_folder_color(look.folder_color());
        self.persist();
        self.theme_task()
    }
}
