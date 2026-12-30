use std::{fmt::Write as _, path::PathBuf, time::Duration};

use zelazo::app::Task;

use crate::{history_menu::Direction, i18n::tr, path_bar::PATH_FIELD, tab::Tab, text_fields::focus_selected};

pub const MIN_COLUMN: f32 = 50.0;
pub const MAX_COLUMN: f32 = 400.0;

pub use crate::{
    dialog_kind::{Dialog, MenuState},
    file_manager::FileManager,
    msg::Msg,
};

pub(crate) const SPLIT_RATIO_RANGE: (f32, f32) = (0.1, 0.9);
/// Below the XDG data folder, where the scripts of the item menu live.
pub(crate) const SCRIPTS_SUBDIR: &str = "mykrut/scripts";

impl FileManager {
    pub fn tab(&self) -> &Tab {
        self.tabs
            .get(self.active)
            .or_else(|| self.tabs.first())
            .expect("there is always a tab")
    }

    pub fn tab_at(&self, index: usize) -> &Tab {
        self.tabs.get(index).unwrap_or_else(|| self.tab())
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let index = if self.active < self.tabs.len() { self.active } else { 0 };
        self.tabs.get_mut(index).expect("there is always a tab")
    }

    pub(crate) fn rebuild_all(&mut self) {
        let shown = self.shown();
        for tab in &mut self.tabs {
            tab.reorder(&shown);
        }
    }

    pub fn reload_all(&mut self) -> Task<Msg> {
        // these listings already see every change the watcher reported so far (mostly our own operation's)
        self.watch_dirty.clear();
        let mut tasks = vec![self.check_results(), self.look_at_disk()];
        tasks.extend(self.tabs.iter_mut().map(Tab::reload));
        Task::batch(tasks)
    }

    pub fn status(&self) -> String {
        // what a drop would do is all that matters then, and beside the counts it would be cut
        if let Some(note) = self
            .status_note
            .as_ref()
            .filter(|_| self.drag_files && self.drag_ghost.is_some())
        {
            return note.clone();
        }
        let mut text = self.tab().status();
        if crate::mock::is_mock() {
            text.insert_str(0, tr("MOCK MODE | "));
        }
        if let Some(error) = &self.error {
            return error.clone();
        }
        if let Some(deleting) = self.deleting_text() {
            let _ = write!(text, " | {deleting}");
        } else if let Some(note) = &self.status_note {
            let _ = write!(text, " | {note}");
        }
        text
    }

    /// The folder shown, and whether as the results of a search in it.
    fn place(&self) -> (PathBuf, bool) {
        let tab = self.tab();
        (tab.current.clone(), tab.search.is_some())
    }

    pub fn apply(&mut self, msg: Msg) -> Task<Msg> {
        if self.has_to_wait(&msg) {
            return Task::after(crate::dialog_start::DIALOG_WAIT, msg);
        }
        let depth = self.undo_stack.len();
        let left = (self.place(), self.status_note.clone());
        let shown = self.tabs_on_screen();
        let theme = if self.tab().in_trash() && crate::trash_view::not_in_the_trash(&msg) {
            self.menu = None;
            self.status_note = Some(tr("Items in the trash can only be restored or deleted").to_owned());
            Task::none()
        } else if self.tab().search.is_some() && crate::search::not_in_a_list(&msg) {
            self.menu = None;
            self.status_note = Some(tr("These files are in several folders; open one of the folders first").to_owned());
            Task::none()
        } else {
            self.apply_msg(msg)
        };
        if self.place() != left.0 && self.status_note == left.1 {
            // it was about what happened in the folder or the results just left
            self.status_note = None;
        }
        self.settle_opened();
        self.keep_scroll_of_shown(shown);
        let offer = self.offer_undo(depth);
        Task::batch([
            theme,
            self.text_theme_task(),
            self.details_thumbnail(),
            self.read_folder_pictures(),
            self.count_in_selected(),
            offer,
            self.left(),
        ])
    }

    fn apply_msg(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(
            msg,
            Msg::Go(_)
                | Msg::Back
                | Msg::Forward
                | Msg::Up
                | Msg::Home
                | Msg::Refresh
                | Msg::NewTab
                | Msg::SelectTab(_)
                | Msg::RowDown { .. }
                | Msg::BackgroundDown(_)
        ) {
            self.error = None;
        }
        match msg {
            Msg::Go(path) => return self.tab_mut().navigate(path, true),
            Msg::OpenLocation => {
                let target = match self.tab().selected_entries().as_slice() {
                    [only] => only
                        .path
                        .parent()
                        .map(|parent| (parent.to_path_buf(), only.path.clone())),
                    _ => None,
                };
                let Some((folder, path)) = target else {
                    return Task::none();
                };
                let task = self.tab_mut().navigate(folder, true);
                self.tab_mut().locate = vec![path];
                return task;
            }
            Msg::Back if self.tab().is_search() => return self.apply_search(Msg::SearchClose),
            Msg::Back => return self.go_history(Direction::Back, 1),
            Msg::Forward => return self.go_history(Direction::Forward, 1),
            Msg::Up => return self.tab_mut().go_up(),
            Msg::Home => {
                if let Some(home) = dirs::home_dir() {
                    return self.tab_mut().navigate(home, true);
                }
            }
            Msg::Refresh => {
                if let Some(list) = self.collection() {
                    return self.refresh_collection(list);
                }
                if self.tab().is_search() {
                    return self.search_again();
                }
                let current = self.tab().current.clone();
                self.watch_dirty.remove(&current);
                return Task::batch([self.tab_mut().reload(), self.look_at_disk()]);
            }
            Msg::Preview(preview) => self.preview(preview),
            Msg::WindowTick => return self.window_tick(),
            Msg::DiskSeen { trash_full, root_space } => return self.disk_seen(trash_full, root_space),
            Msg::Listed {
                tab,
                token,
                result,
                free_space,
            } => return self.listed(tab, token, result, free_space),
            Msg::SubListed { .. } | Msg::ToggleExpand { .. } => return self.apply_expand(msg),
            Msg::ListedChunk { tab, token, entries } => return self.listed_chunk(tab, token, entries),
            Msg::ShowHidden(value) => {
                self.show_hidden = value;
                for tab in &mut self.tabs {
                    tab.selected.forget_counts();
                }
                self.rebuild_all();
                self.persist();
                return self.pump_thumbnails();
            }
            Msg::SortBy(key) => {
                let shown = self.shown();
                let tab = self.tab_mut();
                tab.sort = tab.sort.clicked(key);
                tab.reorder(&shown);
                if let (Some(place), sort) = (tab.looks_of(), tab.sort) {
                    self.folder_sorts.insert(place, sort);
                    self.persist();
                }
                return self.pump_thumbnails();
            }
            Msg::RowDown { .. } => {
                let task = self.apply_pointer(&msg);
                self.save_follow_selection();
                return task;
            }
            Msg::Band { .. }
            | Msg::BandEdgeTick
            | Msg::BandEnd
            | Msg::TabHover { .. }
            | Msg::PlaceHover { .. }
            | Msg::BookmarkSlotHover(_)
            | Msg::DropOver { .. }
            | Msg::PaneHover { .. }
            | Msg::DragEnd { .. }
            | Msg::DragOutEnded(_)
            | Msg::BackgroundDown(_) => return self.apply_pointer(&msg),
            Msg::OpenMenu(x, y, row) => {
                self.open_menu(x, y, row);
                return Task::batch([self.probe_clipboard(), self.find_menu_icons()]);
            }
            Msg::Show(request) => return self.show(&request),
            Msg::ShowAsked(request) => return self.answer_show(&request),
            Msg::StartShowService => self.start_show_service(),
            Msg::OpenHeaderMenu(x, y) => self.open_header_menu(x, y),
            Msg::SideMenu(x, y, entry) => {
                self.open_side_menu((x, y), entry);
                return self.find_menu_icons();
            }
            Msg::BookmarkDragged { .. } | Msg::BookmarkDropped { .. } => return self.apply_bookmark_drag(&msg),
            Msg::TrashFailed(failure) => return self.trash_failed(failure),
            Msg::DeleteProgress(..) | Msg::CancelDelete | Msg::DeleteDone(..) => return self.apply_deleting(msg),
            Msg::WindowFocused(focused) => {
                self.window_focus(focused);
                if focused {
                    return self.recheck_cut();
                }
            }
            Msg::ChooserAccept | Msg::ChooserCancel | Msg::ChooserName(_) | Msg::ChooserFocus => {
                return self.apply_chooser(&msg);
            }
            Msg::TrashSelected => return self.trash_selected(),
            Msg::MenuPick(index) => return self.pick_menu(index),
            Msg::Menu(input) => return self.menu_input(input),
            Msg::PathEdited(text) => return self.path_edited(text),
            Msg::PathSuggested(id, found) => self.path_suggested(id, found),
            Msg::PathSuggestStep(down) => self.path_suggest_step(down),
            Msg::PathSuggestOpen(index) => {
                if let Some(path) = self.tab().suggest.path(index) {
                    return self.tab_mut().navigate(path, true);
                }
            }
            Msg::CompletePath => return self.complete_path(),
            Msg::PathCompleted(id, typed, done) => return self.path_completed(id, &typed, done),
            Msg::EditPath => {
                self.show_path_field();
                return focus_selected(PATH_FIELD.to_owned(), &self.tab().path_text);
            }
            Msg::PathSubmit(text) if crate::remote_uri::is_remote_uri(&text) => {
                return self.apply_remote(Msg::RemoteOpen(text.trim().to_owned()));
            }
            Msg::PathSubmit(text) => {
                let path = self.typed_path(&text);
                self.tab_mut().editing_path = false;
                let open_in = self.this_tab();
                return crate::apart::run(path, move |path| Msg::PathChecked {
                    found: crate::open_in::Found::at(path),
                    path: path.to_path_buf(),
                    open_in,
                });
            }
            Msg::PathChecked { path, found, open_in } => return self.path_checked(path, found, &open_in),
            Msg::Shortcut(key, modifiers, nav) => return self.shortcut(key, modifiers, nav),
            Msg::ToFiles(key, modifiers, nav) => {
                let step = self.shortcut(key, modifiers, nav);
                return Task::batch([step, Task::focus(crate::key_focus::pane_key(self.active))]);
            }
            Msg::TextMenu(input) => return self.apply_field_menu(input),
            Msg::StartNewFile => {
                let name = self.free_name(tr("New file.txt"), false);
                return self.start_name_dialog(Dialog::NewFile, name, false);
            }
            Msg::StartNewFolder => {
                let name = self.free_name(tr("New folder"), true);
                return self.start_name_dialog(Dialog::NewFolder, name, true);
            }
            Msg::StartNewFolderWith => return self.start_new_folder_with(),
            Msg::FolderWithDone { folder, op } => return self.folder_with_done(folder, op),
            Msg::StartRename
            | Msg::Extract
            | Msg::ExtractNeedsPassword { .. }
            | Msg::MakeLink
            | Msg::StartCompress
            | Msg::StartBulkRename => return self.apply_start(msg),
            Msg::Archive(change) => return self.apply_archive(change),
            Msg::Bulk(change) => return self.apply_bulk(change),
            Msg::DialogInput(text) => {
                self.dialog_text = text;
                return self.refresh_bulk_preview();
            }
            Msg::CompressFormat(format) => self.dialog_text = format.rename(&self.dialog_text),
            Msg::CompressPassword(text) => self.compress_password = text,
            Msg::DialogOk => return self.confirm_dialog(),
            Msg::RenameStep(forward) => return self.rename_step(forward),
            Msg::TypeAheadDone => self.type_ahead_done(),
            Msg::ShowPassword(shown) => self.password_shown = shown,
            Msg::ConnectRecent(uri) => return self.connect_recent_picked(uri),
            Msg::ConnectAddress(address) => {
                let focus = crate::text_fields::focus_at_end(crate::dialogs::NAME_FIELD.to_owned(), &address);
                self.dialog_text = address;
                return focus;
            }
            Msg::DialogCancel => {
                self.dialog = None;
                self.error = None;
            }
            Msg::Finished(result) => {
                match result {
                    Ok(note) => self.status_note = Some(note),
                    Err(e) => {
                        // a note like "Mounting ..." is over once its task failed
                        self.status_note = None;
                        self.error = Some(e);
                    }
                }
                return self.reload_all();
            }
            Msg::SelectAll => self.tab_mut().select_all(),
            Msg::InvertSelection => self.tab_mut().invert_selection(),
            Msg::StartSelectPattern => self.start_dialog(Dialog::SelectPattern, String::new()),
            Msg::NewTab
            | Msg::CloseTab(_)
            | Msg::OtherPane
            | Msg::TabMenu(..)
            | Msg::ReopenTab
            | Msg::OpenInBackgroundTab(_)
            | Msg::MiddleClickRow(_)
            | Msg::SelectTab(_)
            | Msg::MoveTab { .. }
            | Msg::CycleTab(_)
            | Msg::TabWheel(_)
            | Msg::ToggleSplit => return self.apply_tabs(msg),
            Msg::CrumbMenu(x, y, path) => {
                self.folder_menu(path, (x, y));
                return self.find_menu_icons();
            }
            Msg::HistoryMenu(x, y, direction) => self.open_history_menu(x, y, direction),
            Msg::Nop => {}
            Msg::DropDecided { op, paths, dest } => {
                self.begin_transfer_to(crate::transfer::ClipboardJob { paths, op }, dest);
            }
            Msg::WentApart => return Task::keep_view(),
            Msg::CopyPath => return self.copy_paths_as_text(),
            Msg::SidebarResize(px) => {
                self.sidebar_px = px.clamp(120.0, 500.0);
                self.persist();
            }
            Msg::SplitResize(ratio) => self.split_ratio = ratio.clamp(SPLIT_RATIO_RANGE.0, SPLIT_RATIO_RANGE.1),
            Msg::Activate(tab, inner) => {
                if tab < self.tabs.len() {
                    self.set_active(tab);
                }
                return self.apply(*inner);
            }
            Msg::Notifying(ended, inner) => return self.notify_inner(ended, *inner),
            Msg::ToggleView | Msg::SetViewMode(_) => {
                let tab = self.tab_mut();
                tab.mode = match msg {
                    Msg::SetViewMode(mode) => mode,
                    _ => tab.mode.toggled(),
                };
                let (place, mode) = (tab.looks_of(), tab.mode);
                if mode.is_cells() {
                    // only rows can show what is inside what, and fold it
                    let shown = self.shown();
                    self.tab_mut().fold_all(&shown);
                }
                if let Some(place) = place {
                    self.folder_views.insert(place, mode);
                    self.persist();
                }
                return Task::batch([
                    self.pump_thumbnails(),
                    Task::timer("thumbs", Duration::from_millis(250), Msg::ThumbTick),
                ]);
            }
            Msg::GridVisible { tab, range } => {
                if let Some(tab) = self.tabs.get_mut(tab) {
                    tab.visible = range;
                }
                // the rename popover sits on its row only while that row is in the visible range
                let reads_range = self.dialog.is_some();
                return self.pump_keeping_view(reads_range);
            }
            Msg::ThumbTick => return self.pump_keeping_view(false),
            Msg::ToggleDetails => {
                self.show_details = !self.show_details;
                self.persist();
            }
            Msg::ToggleSidebar => {
                self.show_sidebar = !self.show_sidebar;
                self.persist();
            }
            Msg::OpenSelected => return self.open_selected(),
            Msg::Columns(change) => return self.apply_columns(change),
            Msg::DirsCounted { .. } | Msg::SetCountItems(_) | Msg::SetThumbnails(_) => return self.apply_counts(msg),
            Msg::SelectedCounted {
                tab,
                token,
                hidden,
                counts,
            } => self.selected_counted(tab, token, hidden, counts),
            Msg::ThumbFolder { folder, network } => {
                self.thumbs.folder_known(folder, network);
                return self.pump_thumbnails();
            }
            Msg::ThumbReady { path, ready } => {
                self.thumbs.finished(path, ready);
                return self.pump_thumbnails();
            }
            Msg::ZoomWheel(scale) => self.turn_zoom_wheel(scale),
            Msg::Zoom(_) | Msg::ZoomBy(_) | Msg::SetZoom(_) | Msg::ZoomReset => self.zoom(&msg),
            Msg::Undo
            | Msg::Redo
            | Msg::UndoDone { .. }
            | Msg::Done { .. }
            | Msg::UndoOfferExpired
            | Msg::Recorded(_) => {
                return self.apply_undo(msg);
            }
            Msg::ShowAbout => self.start_dialog(Dialog::About, String::new()),
            Msg::OpenSettings
            | Msg::OpenSettingsAt(_)
            | Msg::CloseSettings
            | Msg::SettingsPage(_)
            | Msg::SetThemeMode(_)
            | Msg::SetLook(_)
            | Msg::SetSystemAccent(_)
            | Msg::SetThumbSize(_)
            | Msg::SetThumbLimit(_)
            | Msg::SetItemSize(_)
            | Msg::SetColumn(..)
            | Msg::SetIconStyle(_)
            | Msg::SetLanguage(_)
            | Msg::SetMenuBar(_)
            | Msg::ResizeColumn(..) => {
                return self.apply_settings(&msg);
            }
            Msg::SetSingleClick(_)
            | Msg::SetFoldersFirst(_)
            | Msg::SetTyping(_)
            | Msg::SetExpandable(_)
            | Msg::SetAnswerShow(_)
            | Msg::SetGridCaption(_)
            | Msg::GridCaptionMenu(_)
            | Msg::SetDateFormat(_)
            | Msg::SetDefaultView(_)
            | Msg::SetRestoreTabs(_)
            | Msg::RestoreSession
            | Msg::RowClick(_) => {
                return self.apply_behavior(&msg);
            }
            Msg::SetScriptAction(_) | Msg::RunScript(_) | Msg::NothingOpens(_) => return self.apply_script(&msg),
            Msg::MenuBar(input) => return self.apply_menu_bar(input),
            Msg::ApplyTheme => {
                return self.theme_task();
            }
            Msg::OpenAsRoot(folder) => self.started(crate::spawn::open_as_root(&folder)),
            Msg::AddBookmark | Msg::RemoveBookmark(_) | Msg::OpenInNewTab | Msg::OpenInNewWindow => {
                return self.apply_places(msg);
            }
            Msg::SearchOpen
            | Msg::SearchClose
            | Msg::SearchToResults
            | Msg::ShowRecent
            | Msg::ShowStarred
            | Msg::ResultsChecked { .. }
            | Msg::SearchEdited(_)
            | Msg::SearchKind(_)
            | Msg::SearchDate(_)
            | Msg::SearchSize(_)
            | Msg::SearchContents(_)
            | Msg::SearchStart { .. }
            | Msg::SearchBatch { .. }
            | Msg::SearchDone { .. } => return self.apply_search(msg),
            Msg::SetAutoRefresh(_)
            | Msg::WatchChanged(_)
            | Msg::WatchRefresh
            | Msg::WatchBegun(..)
            | Msg::WatchLost(_)
            | Msg::ListingBegun { .. } => return self.apply_watch(msg),
            Msg::DevicesTick
            | Msg::DevicesChanged
            | Msg::EjectDevice(_)
            | Msg::DevicesListed(_)
            | Msg::OpenDevice(_)
            | Msg::MountDevice(_)
            | Msg::UnmountDevice(_)
            | Msg::MountImage
            | Msg::UnlockRefused { .. }
            | Msg::DeviceReleased { .. }
            | Msg::DeviceMounted { .. } => return self.apply_devices(msg),
            Msg::RemoteOpen(_)
            | Msg::StartConnect
            | Msg::StartNetwork
            | Msg::NetworkScanned(_)
            | Msg::SharesListed(_)
            | Msg::NetworkOpen(_)
            | Msg::RemoveServer(_)
            | Msg::EditServer(_)
            | Msg::Connect(_)
            | Msg::LoginInput(..)
            | Msg::StopConnecting
            | Msg::ServerAnswered { .. } => {
                return self.apply_remote(msg);
            }
            Msg::ShowOpenWith
            | Msg::CloseOpenWith
            | Msg::OpenWithPick(_)
            | Msg::OpenWithDefault(_)
            | Msg::OpenWithCommand(_)
            | Msg::OpenWithQuery(_)
            | Msg::OpenWithStep(_)
            | Msg::OpenWithRun => return self.apply_open_with(msg),
            Msg::Pick(pick) => return self.apply_pick(pick),
            Msg::Tree(msg) => return self.apply_tree(msg),
            Msg::Recent(msg) => return self.apply_recent(msg),
            Msg::Star(star) => return self.apply_star(star),
            Msg::Pin(pin) => return self.pin_selected(pin),
            Msg::PaintFolders(color) => return self.paint_folders(&self.selected_folders(), color),
            Msg::FolderPictureRead(picture, ready) => self.folder_picture_read(picture, ready),
            Msg::StarPath(path, star) => return self.star_paths(&[path], star),
            Msg::DetailsMedia { path, rows } => self.details_media.probed(&path, rows),
            Msg::Keys(msg) => return self.apply_keys(msg),
            Msg::Frame(zelazo::widgets::FrameInput::Window(request)) => return Task::window(request),
            Msg::Frame(zelazo::widgets::FrameInput::Close) | Msg::Quit => return self.leave(),
            Msg::ShowProperties
            | Msg::CloseProperties
            | Msg::PropsOpenLocation
            | Msg::PropsRename
            | Msg::PropsPicture
            | Msg::PropsMode(..)
            | Msg::PropsApplyMode
            | Msg::PropsCount(..)
            | Msg::Props(_) => return self.apply_props(&msg),
            Msg::TogglePreview
            | Msg::StepPreview(_)
            | Msg::ClosePreview
            | Msg::OpenPreviewed
            | Msg::PreviewLoaded(..) => {
                return self.apply_preview(msg);
            }
            other => return self.apply_transfer(other),
        }
        Task::none()
    }
}
