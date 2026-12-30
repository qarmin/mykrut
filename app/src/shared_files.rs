//! What another window changed shows up in this one: bookmarks, servers, stars, pins, folder looks, the preferences of
//! the settings dialog and the shortcuts. How a window looks at its folders (view, order, columns, zoom, bars) stays its own.

use std::path::PathBuf;

use zelazo::app::Task;

use crate::{
    behavior::Behavior,
    config_file::Stamps,
    dir_counts::Reach,
    i18n::{LanguageChoice, trf},
    icons::IconStyle,
    keymap::Keymap,
    model::{FileManager, Msg},
    path_set::{self, PathSet},
    theme_mode::ThemeMode,
    thumb_limit::ThumbLimit,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shared {
    Bookmarks,
    /// Of Nemo and the GTK file dialogs.
    GtkBookmarks,
    Servers,
    Starred,
    Pinned,
    Colors,
    Pictures,
    Settings,
    Shortcuts,
}

impl Shared {
    const ALL: [Self; 9] = [
        Self::Bookmarks,
        Self::GtkBookmarks,
        Self::Servers,
        Self::Starred,
        Self::Pinned,
        Self::Colors,
        Self::Pictures,
        Self::Settings,
        Self::Shortcuts,
    ];

    fn file(self) -> Option<PathBuf> {
        match self {
            Self::Bookmarks => crate::bookmarks::file(),
            Self::GtkBookmarks => crate::gtk_bookmarks::file(),
            Self::Servers => crate::servers::file(),
            Self::Starred => path_set::file(crate::starred::FILE_NAME),
            Self::Pinned => path_set::file(crate::pinned::FILE_NAME),
            Self::Colors => crate::folder_color::file(),
            Self::Pictures => crate::folder_picture::file(),
            Self::Settings => crate::settings::settings_path(),
            Self::Shortcuts => crate::keymap::file(),
        }
    }
}

fn changed(stamps: &mut Stamps) -> Vec<Shared> {
    let changed = |shared: &Shared| shared.file().is_some_and(|file| stamps.changed(&file));
    Shared::ALL.into_iter().filter(changed).collect()
}

/// The files as this window just read them.
pub fn stamps() -> Stamps {
    let mut stamps = Stamps::default();
    changed(&mut stamps);
    stamps
}

/// Tells once about files that could not be read; `None` when all could.
pub fn broken_files_text() -> Option<String> {
    let copies = crate::config_file::take_set_aside(&crate::bookmarks::config_dir()?);
    let names: Vec<String> = copies.iter().map(|copy| copy.display().to_string()).collect();
    (!names.is_empty()).then(|| {
        trf(
            "A settings file could not be read, so mykrut starts without it. It was kept as {files}",
            &[("files", &names.join(", "))],
        )
    })
}

impl FileManager {
    /// Takes over what another window wrote; `None` when nothing changed.
    pub(crate) fn reread_shared(&mut self) -> Option<Task<Msg>> {
        let files = changed(&mut self.shared_stamps);
        if files.is_empty() {
            return None;
        }
        let mut tasks = Vec::new();
        for file in files {
            match file {
                Shared::Bookmarks => self.bookmarks = crate::bookmarks::load(),
                Shared::GtkBookmarks => self.gtk_bookmarks = crate::gtk_bookmarks::load(),
                Shared::Servers => self.servers = crate::servers::load(),
                Shared::Starred => self.starred = PathSet::load(crate::starred::FILE_NAME),
                Shared::Pinned => self.pinned = PathSet::load(crate::pinned::FILE_NAME),
                Shared::Colors => self.folder_colors = crate::folder_color::load(),
                Shared::Pictures => self.folder_pictures = crate::folder_picture::load(),
                Shared::Settings => tasks.push(self.take_preferences()),
                Shared::Shortcuts => self.keymap = Keymap::load(crate::bookmarks::config_dir().as_deref()),
            }
        }
        let shown = self.shown();
        for tab in &mut self.tabs {
            tab.rebuild_keeping_cursor(&shown);
        }
        tasks.push(self.pump_thumbnails());
        Some(Task::batch(tasks))
    }

    /// Takes over the preferences another window saved, each as if it was set here.
    fn take_preferences(&mut self) -> Task<Msg> {
        let theirs = crate::settings::load();
        let behavior = Behavior::from_settings(&theirs);
        let mode = ThemeMode::of(theirs.follow_system_theme, theirs.dark_theme);
        let look = theirs.look.parse().unwrap_or_default();
        let icons = IconStyle::from_setting(theirs.icon_style);
        let language = LanguageChoice::from_setting(theirs.language);
        let (counts, thumbs) = (
            Reach::from_index(theirs.count_items),
            Reach::from_index(theirs.thumbnails),
        );
        let limit = ThumbLimit::from_index(theirs.thumbnail_limit);
        let own = self.behavior;
        let changes = [
            (look != self.look, Msg::SetLook(look)),
            (mode != self.theme_mode(), Msg::SetThemeMode(mode)),
            (
                theirs.system_accent != self.system_accent,
                Msg::SetSystemAccent(theirs.system_accent),
            ),
            (icons != self.icon_style, Msg::SetIconStyle(icons)),
            (language != self.language, Msg::SetLanguage(language)),
            (counts != self.dir_counts.mode, Msg::SetCountItems(counts)),
            (thumbs != self.thumbs.reach, Msg::SetThumbnails(thumbs)),
            (limit != self.thumbs.limit, Msg::SetThumbLimit(limit)),
            (
                theirs.thumb_size != self.thumb_size_index,
                Msg::SetThumbSize(theirs.thumb_size),
            ),
            (
                theirs.watch_folders != self.auto_refresh,
                Msg::SetAutoRefresh(theirs.watch_folders),
            ),
            (behavior.typing != own.typing, Msg::SetTyping(behavior.typing)),
            (
                behavior.grid_caption != own.grid_caption,
                Msg::SetGridCaption(behavior.grid_caption),
            ),
            (
                behavior.date_format != own.date_format,
                Msg::SetDateFormat(behavior.date_format),
            ),
            (behavior.scripts != own.scripts, Msg::SetScriptAction(behavior.scripts)),
            (
                behavior.expandable != own.expandable,
                Msg::SetExpandable(behavior.expandable),
            ),
            (
                behavior.single_click != own.single_click,
                Msg::SetSingleClick(behavior.single_click),
            ),
            (
                behavior.folders_first != own.folders_first,
                Msg::SetFoldersFirst(behavior.folders_first),
            ),
            (
                behavior.answer_show != own.answer_show,
                Msg::SetAnswerShow(behavior.answer_show),
            ),
        ];
        // the last window closed is the one whose tabs are kept, so this one's are not saved now
        self.behavior.restore_tabs = behavior.restore_tabs;
        let tasks: Vec<_> = changes
            .into_iter()
            .filter_map(|(differs, change)| differs.then(|| self.apply(change)))
            .collect();
        self.agree_on_settings();
        Task::batch(tasks)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        model::Msg,
        tests::{fixture, harness},
    };

    #[test]
    fn a_bookmark_made_in_another_window_shows_up_and_survives_one_made_here() {
        let dir = fixture("two-windows");
        let mut h = harness(&dir);
        let file = crate::bookmarks::file().unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[[bookmark]]\nname = \"Other\"\npath = \"/other\"\n").unwrap();
        h.send(Msg::AddBookmark);
        let paths = || -> Vec<String> {
            let saved = crate::config_file::peek::<crate::bookmarks::BookmarkStore>(&file);
            saved.entries.into_iter().map(|e| e.path).collect()
        };
        assert_eq!(paths(), ["/other", dir.to_str().unwrap()]);
        h.send(Msg::WindowTick);
        assert_eq!(h.app().bookmarks.entries.len(), 2);
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_preference_set_in_another_window_is_taken_over_and_not_reverted_by_this_one() {
        let dir = fixture("two-windows-settings");
        let mut h = harness(&dir);
        h.send(Msg::ShowHidden(true));
        h.send(Msg::WindowTick);
        h.settle();
        crate::write_later::flush();
        let file = crate::settings::settings_path().unwrap();
        let other_window = |change: &dyn Fn(&mut toml::Table)| {
            let mut table: toml::Table = toml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            change(&mut table);
            // another size tells the change apart from the last one within the same moment
            let text = format!("{}# {}\n", toml::to_string(&table).unwrap(), "x".repeat(table.len()));
            std::fs::write(&file, text).unwrap();
        };
        let saved = || -> toml::Table { toml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap() };
        other_window(&|table| {
            table.insert("look".into(), "mint".into());
            table.insert("single_click".into(), true.into());
            table.insert("sidebar_width".into(), 333.into());
        });
        h.send(Msg::WindowTick);
        h.settle();
        assert!(
            std::fs::read_to_string(&file).unwrap().contains("# x"),
            "taking over writes nothing"
        );
        assert_eq!(h.app().look, crate::look::Look::Mint);
        assert!(h.app().behavior.single_click);
        assert!(
            h.app().sidebar_px < 333.0,
            "the width of the sidebar is one of the window"
        );
        assert!(h.diagnostics().unwrap().is_empty(), "{:?}", h.diagnostics());

        other_window(&|table| {
            table.insert("single_click".into(), false.into());
        });
        h.send(Msg::ShowHidden(false));
        crate::write_later::flush();
        assert_eq!(
            saved().get("single_click"),
            Some(&false.into()),
            "a later change there is kept by a save here"
        );
        assert_eq!(saved().get("look"), Some(&"mint".into()));
        assert_eq!(saved().get("show_hidden"), Some(&false.into()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_file_is_named_at_the_start() {
        let dir = fixture("broken-start");
        crate::tests::isolate_cache();
        let file = crate::bookmarks::file().unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[[bookmark]\n").unwrap();
        let mut h = harness(&dir);
        h.send(Msg::WindowTick);
        let error = h.app().error.clone().unwrap_or_default();
        assert!(error.contains("bookmarks.toml") && error.contains("broken"), "{error}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
