use std::path::PathBuf;

use tracing::warn;
use zelazo::{
    app::{Element, Key, Space, Task, ViewCx},
    ir::{Align, Dimension, Edges, LayoutStyle, Role, Size, State, Style, Token, tokens::color},
    widgets::{ElementExt, button, checkbox, dialog, muted, row, text_input, virtual_list},
};

use crate::{
    default_app::{self, DesktopApp},
    dialogs::dismissable,
    i18n::tr,
    model::{FileManager, Msg},
};

const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 240.0;

pub struct OpenWith {
    pub paths: Vec<PathBuf>,
    pub mime: Option<String>,
    pub apps: Vec<DesktopApp>,
    pub default_id: Option<String>,
    pub chosen: Option<usize>,
    pub set_default: bool,
    pub command: String,
    /// Typed in the search field: only applications whose name or program contains it are listed.
    pub query: String,
    /// Bumped when Up / Down moves the choice, so the list scrolls it into view.
    reveal: u64,
}

impl OpenWith {
    fn new(paths: Vec<PathBuf>) -> Self {
        let mime = paths.first().and_then(|p| default_app::mime_for(p));
        let mut apps = default_app::apps_for_mime(mime.as_deref());
        let custom = crate::settings::load().custom_commands;
        apps.extend(custom.into_iter().map(|cmd| DesktopApp {
            id: String::new(),
            name: cmd.clone(),
            exec: cmd,
            recommended: false,
            icon: None,
        }));
        let default_id = mime.as_deref().and_then(default_app::default_desktop_id);
        let chosen = default_id
            .as_ref()
            .and_then(|id| apps.iter().position(|a| &a.id == id))
            .or_else(|| (!apps.is_empty()).then_some(0));
        Self {
            paths,
            mime,
            apps,
            default_id,
            chosen,
            set_default: false,
            command: String::new(),
            query: String::new(),
            reveal: 0,
        }
    }

    /// Indexes into `apps` of the applications the search lets through, in list order.
    pub fn shown(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        self.apps
            .iter()
            .enumerate()
            .filter(|(_, app)| {
                let program = app.exec.split_whitespace().next().unwrap_or_default();
                query.is_empty() || app.name.to_lowercase().contains(&query) || program.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn set_query(&mut self, query: String) {
        self.query = query;
        let shown = self.shown();
        if self.chosen.is_none_or(|c| !shown.contains(&c)) {
            self.chosen = shown.first().copied();
        }
    }

    /// Moves the choice `by` rows within the shown applications (Up / Down in the search field).
    fn step(&mut self, by: isize) {
        let shown = self.shown();
        let at = self.chosen.and_then(|c| shown.iter().position(|i| *i == c));
        let next = match at {
            Some(at) => at.saturating_add_signed(by).min(shown.len().saturating_sub(1)),
            None => 0,
        };
        if let Some(index) = shown.get(next) {
            self.chosen = Some(*index);
            self.reveal += 1;
        }
    }
}

pub fn app_icons(apps: &[DesktopApp]) -> Vec<String> {
    apps.iter().filter_map(|app| app.icon.clone()).collect()
}

/// Looks up icons as desktop files name them off the UI thread; the view draws a generic icon until the task ends.
pub fn find_icons(icons: Vec<String>) -> Task<Msg> {
    if icons.is_empty() {
        return Task::none();
    }
    Task::run(move || {
        crate::icons::find_app_icons(&icons);
        Msg::Nop
    })
}

/// An application's icon before its name in a list row.
pub fn app_row_content(key: &str, app: &DesktopApp, label: String) -> [Element<Msg>; 2] {
    [
        crate::icons::app(format!("{key}-icon"), app.icon.as_deref(), APP_ICON),
        Element::text(format!("{key}-label"), label),
    ]
}

const APP_ICON: u32 = 20;
pub const SEARCH_KEY: &str = "ow-search";
const LIST_KEY: &str = "open-with-list";

const MAX_CUSTOM_COMMANDS: usize = 8;

fn push_recent(list: &mut Vec<String>, command: &str) {
    list.retain(|c| c != command);
    list.insert(0, command.to_owned());
    list.truncate(MAX_CUSTOM_COMMANDS);
}

fn remember_command(command: &str) {
    let mut settings = crate::settings::load();
    push_recent(&mut settings.custom_commands, command);
    if let Err(e) = crate::settings::save(&settings) {
        warn!(error = %e, "could not save custom command");
    }
}

impl FileManager {
    pub(crate) fn apply_open_with(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::ShowOpenWith => {
                self.menu = None;
                let paths: Vec<PathBuf> = self
                    .tab()
                    .selected_entries()
                    .into_iter()
                    .filter(|e| !e.is_dir())
                    .map(|e| e.path.clone())
                    .collect();
                if !paths.is_empty() {
                    let state = OpenWith::new(paths);
                    let icons = find_icons(app_icons(&state.apps));
                    self.open_with = Some(state);
                    return Task::batch([Task::focus(SEARCH_KEY), icons]);
                }
            }
            Msg::CloseOpenWith => self.open_with = None,
            Msg::OpenWithPick(index) => {
                if let Some(state) = &mut self.open_with {
                    state.chosen = Some(index).filter(|i| *i < state.apps.len());
                }
            }
            Msg::OpenWithDefault(value) => {
                if let Some(state) = &mut self.open_with {
                    state.set_default = value;
                }
            }
            Msg::OpenWithQuery(text) => {
                if let Some(state) = &mut self.open_with {
                    state.set_query(text);
                }
            }
            Msg::OpenWithStep(by) => {
                if let Some(state) = &mut self.open_with {
                    state.step(by);
                }
            }
            Msg::OpenWithCommand(text) => {
                if let Some(state) = &mut self.open_with {
                    state.command = text;
                }
            }
            Msg::OpenWithRun => {
                let Some(state) = self.open_with.take() else {
                    return Task::none();
                };
                let command = state.command.trim();
                let exec = if command.is_empty() {
                    state.chosen.and_then(|i| state.apps.get(i)).map(|a| a.exec.clone())
                } else if command.contains('%') {
                    Some(command.to_owned())
                } else {
                    Some(format!("{command} %U"))
                };
                let Some(exec) = exec else { return Task::none() };
                if let Err(e) = default_app::launch(&exec, &state.paths) {
                    warn!(error = %e, "open with failed");
                    self.error = Some(crate::i18n::trf(
                        "Could not start the application: {error}",
                        &[("error", &format!("{e:#}"))],
                    ));
                    return Task::none();
                }
                if !command.is_empty() {
                    remember_command(command);
                }
                let new_default = state
                    .chosen
                    .and_then(|i| state.apps.get(i))
                    .filter(|a| !a.id.is_empty() && state.set_default && command.is_empty());
                let saved = match (new_default, state.mime.as_deref()) {
                    (Some(app), Some(mime)) => default_app::set_default(mime, &app.id),
                    _ => Ok(()),
                };
                if let Err(e) = saved {
                    self.error = Some(crate::i18n::trf(
                        "Could not save the default application: {error}",
                        &[("error", &format!("{e:#}"))],
                    ));
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(crate) fn open_with_dialog(cx: &ViewCx, state: &OpenWith) -> Element<Msg> {
        let shown = state.shown();
        let chosen_row = state.chosen.and_then(|c| shown.iter().position(|i| *i == c));
        #[expect(clippy::cast_precision_loss, reason = "a row offset in pixels")]
        let reveal_y = chosen_row.map_or(0.0, |row| {
            f64::from(ROW_HEIGHT) * row as f64 - f64::from(LIST_HEIGHT) / 2.0
        });
        let list = virtual_list(cx, LIST_KEY, tr("Applications"), shown.len(), ROW_HEIGHT)
            .height(LIST_HEIGHT)
            .scroll_to(state.reveal, reveal_y)
            .build(|row| {
                let Some((i, app)) = shown.get(row).and_then(|i| state.apps.get(*i).map(|a| (*i, a))) else {
                    return Element::container(format!("ow-empty-{row}"));
                };
                let selected = state.chosen == Some(i);
                let mut label = app.name.clone();
                if state.default_id.as_deref() == Some(app.id.as_str()) {
                    label.push_str(" (default)");
                } else if app.recommended {
                    label.push_str(" (recommended)");
                }
                let fill = if selected { color::SELECTION } else { color::SURFACE };
                Element::new(format!("ow-row-{row}"), Role::ListItem)
                    .named(app.name.clone())
                    .state(State {
                        selected,
                        ..State::default()
                    })
                    .layout(LayoutStyle {
                        align_items: Align::Center,
                        gap: cx.space(Space::Sm),
                        padding: Edges::symmetric(0.0, 8.0),
                        size: Size {
                            width: Dimension::Percent(100.0),
                            height: Dimension::Px(ROW_HEIGHT),
                        },
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        fill: Some(Token::new(fill)),
                        ..Style::default()
                    })
                    .with_children(app_row_content(&format!("ow-row-{row}"), app, label))
                    .on_pointer_down(move |p| {
                        if p.clicks >= 2 {
                            Msg::OpenWithRun
                        } else {
                            Msg::OpenWithPick(i)
                        }
                    })
            });
        let subtitle = state.mime.as_deref().map_or_else(
            || tr("unknown type").to_owned(),
            |mime| crate::format_util::kind_detail(Some(mime), false),
        );
        let search = text_input(cx, SEARCH_KEY, tr("Search applications"), state.query.clone())
            .placeholder(tr("Search applications"))
            .build()
            .on_input(Msg::OpenWithQuery)
            .on_submit(|_| Msg::OpenWithRun)
            .on_key(|key, _| match key {
                Key::Down => Some(Msg::OpenWithStep(1)),
                Key::Up => Some(Msg::OpenWithStep(-1)),
                _ => None,
            });
        let list = if shown.is_empty() {
            muted("ow-no-match", tr("No application matches the search"))
        } else {
            list
        };
        let command = text_input(cx, "ow-command", tr("Or type a command"), state.command.clone())
            .build()
            .on_input(Msg::OpenWithCommand)
            .on_submit(|_| Msg::OpenWithRun);
        let can_default = state.mime.is_some() && state.command.trim().is_empty();
        let default_box = checkbox(
            cx,
            "ow-default",
            tr("Always use this application"),
            state.set_default && can_default,
        )
        .on_toggle(Msg::OpenWithDefault);
        let can_run = state.chosen.is_some() || !state.command.trim().is_empty();
        let buttons = row(
            cx,
            "ow-buttons",
            Space::Sm,
            [
                button(cx, "ow-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::CloseOpenWith),
                button(cx, "ow-run", tr("Open"))
                    .primary()
                    .disabled(!can_run)
                    .build::<Msg>()
                    .on_press(Msg::OpenWithRun),
            ],
        );
        dismissable(
            dialog(
                cx,
                "open-with",
                tr("Open with"),
                [
                    muted("ow-mime", subtitle),
                    search,
                    list,
                    muted("ow-command-hint", tr("Or run a command (the files are appended):")),
                    command,
                    default_box,
                    buttons,
                ],
            ),
            Msg::CloseOpenWith,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_commands_are_unique_and_bounded() {
        let mut list = Vec::new();
        for i in 0..12 {
            push_recent(&mut list, &format!("cmd{i}"));
        }
        push_recent(&mut list, "cmd5");
        assert_eq!(list.len(), MAX_CUSTOM_COMMANDS);
        assert_eq!(list[0], "cmd5");
        assert_eq!(list.iter().filter(|c| *c == "cmd5").count(), 1);
    }
}
