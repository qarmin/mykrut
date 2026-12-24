//! The view of the "Copy to..." and "Move to..." dialog: places, the folder list and the new folder field.

use std::path::{Path, PathBuf};

use mykrut_core::copy_progress::Op;
use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, State, Style, TextAlign, Token,
        tokens::color,
    },
    widgets::{ElementExt, button, dialog_with_width, muted, row, text_input, virtual_list},
};

use crate::{
    folder_pick::{FolderPick, LIST_KEY, PickGoal, PickMsg, goal_verb},
    i18n::{tr, trn},
    icons,
    location_column::home_text,
    model::{FileManager, Msg},
    text_fields::FieldMenu,
};

const DIALOG_WIDTH: f32 = 600.0;
const PLACES_WIDTH: f32 = 180.0;
const SCROLL_BAR_ROOM: f32 = 12.0;
const ROW_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 280.0;
const ICON_SIZE: u32 = 18;
pub(crate) const NEW_NAME_KEY: &str = "pick-new-name";
const FOLDER_ICON: &str = "folder";
const PICTURE_ICON: &str = "image";
const DEVICE_ICON: &str = "disk-removable";

/// A shortcut of the places column.
struct Target<'a> {
    name: &'a str,
    path: PathBuf,
    icon: &'a str,
}

impl FileManager {
    /// Places without the trash, then bookmarks and mounted devices, as in the sidebar.
    fn pick_targets(&self) -> Vec<Target<'_>> {
        let trash = mykrut_core::trash_io::trash_files_dir();
        let places = self
            .places
            .iter()
            .filter(|p| Some(&p.path) != trash.as_ref())
            .map(|p| Target {
                name: &p.name,
                path: p.path.clone(),
                icon: p.icon,
            });
        let bookmarks = self.bookmarks.entries.iter().map(|b| Target {
            name: &b.name,
            path: PathBuf::from(&b.path),
            icon: FOLDER_ICON,
        });
        let others = self.other_bookmarks().filter_map(|b| match &b.target {
            crate::gtk_bookmarks::Target::Folder(path) => Some(Target {
                name: &b.name,
                path: path.clone(),
                icon: FOLDER_ICON,
            }),
            crate::gtk_bookmarks::Target::Server(_) => None,
        });
        let devices = self.devices.iter().filter_map(|d| {
            d.mount.as_ref().map(|mount| Target {
                name: &d.name,
                path: mount.clone(),
                icon: DEVICE_ICON,
            })
        });
        places.chain(bookmarks).chain(others).chain(devices).collect()
    }

    pub(crate) fn folder_pick_dialog(&self, cx: &ViewCx, pick: &FolderPick) -> Element<Msg> {
        let count = pick.paths.len() as u64;
        let title = match pick.goal {
            PickGoal::Transfer(Op::Copy) => trn(count, "Copy {n} item to", "Copy {n} items to", &[]),
            PickGoal::Transfer(Op::Move) => trn(count, "Move {n} item to", "Move {n} items to", &[]),
            PickGoal::Extract => trn(count, "Extract {n} archive to", "Extract {n} archives to", &[]),
            PickGoal::Picture => Self::picture_title(pick),
        };
        let has_parent = pick.dir.parent().is_some_and(|p| !crate::mock::outside_sandbox(p));
        let up = button(cx, "pick-up", tr("Up"))
            .secondary()
            .disabled(!has_parent)
            .on_press(Msg::Pick(PickMsg::Up));
        let home = dirs::home_dir();
        let location = muted("pick-location", home_text(&pick.dir, home.as_deref()));
        let new_folder = (pick.goal != PickGoal::Picture).then(|| {
            button(cx, "pick-new", tr("New folder"))
                .ghost()
                .disabled(pick.new_name.is_some() || pick.loading || pick.error.is_some())
                .on_press(Msg::Pick(PickMsg::NewFolder))
        });
        let header = row(
            cx,
            "pick-header",
            Space::Sm,
            [up, crate::view::fill(location)].into_iter().chain(new_folder),
        );
        let browser = Element::container("pick-browser")
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                gap: cx.space(Space::Sm),
                ..LayoutStyle::default()
            })
            .child(self.pick_places(cx, &pick.dir))
            .child(self.pick_list(cx, pick));
        let blocked = self.pick_blocked(pick);
        let note = match (&pick.error, blocked) {
            (Some(error), _) => error.clone(),
            (None, Some(why)) => why.text().to_owned(),
            (None, None) if pick.goal == PickGoal::Picture => home_text(&pick.destination(), home.as_deref()),
            (None, None) => crate::i18n::trf(
                "Into {folder}",
                &[("folder", &home_text(&pick.destination(), home.as_deref()))],
            ),
        };
        let note = muted("pick-note", note);
        let note = match self.picture_sample(pick) {
            Some(sample) => row(cx, "pick-note-row", Space::Md, [sample, crate::view::fill(note)]),
            None => note,
        };
        let confirm = button(cx, "pick-ok", goal_verb(pick.goal))
            .primary()
            .disabled(blocked.is_some() || pick.error.is_some())
            .on_press(Msg::Pick(PickMsg::Confirm));
        let buttons = crate::dialogs::footer(
            cx,
            "pick-buttons",
            [
                button(cx, "pick-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::Pick(PickMsg::Cancel)),
                confirm,
            ],
        );
        crate::dialog_fit::fitted(dialog_with_width(
            cx,
            "pick",
            &title,
            DIALOG_WIDTH,
            [header]
                .into_iter()
                .chain(Self::new_folder_field(cx, pick))
                .chain([browser, note, buttons]),
        ))
        .on_key(|key, modifiers| {
            matches!(key, Key::Escape | Key::Up | Key::Down | Key::Backspace)
                .then_some(Msg::Pick(PickMsg::Key(key, modifiers)))
        })
    }

    fn new_folder_field(cx: &ViewCx, pick: &FolderPick) -> Option<Element<Msg>> {
        let name = pick.new_name.as_ref()?;
        let field = text_input(cx, NEW_NAME_KEY, tr("Folder name"), name.clone())
            .build()
            .with_menu(cx)
            .on_input(|text| Msg::Pick(PickMsg::NewName(text)))
            .on_submit(|_| Msg::Pick(PickMsg::CreateFolder));
        let create = button(cx, "pick-new-create", tr("Create"))
            .secondary()
            .disabled(name.trim().is_empty())
            .on_press(Msg::Pick(PickMsg::CreateFolder));
        let cancel = button(cx, "pick-new-cancel", tr("Cancel"))
            .ghost()
            .on_press(Msg::Pick(PickMsg::CancelNew));
        let line = row(
            cx,
            "pick-new-row",
            Space::Sm,
            [crate::view::fill(field), create, cancel],
        );
        Some(match &pick.new_error {
            Some(error) => Element::container("pick-new-box")
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    gap: cx.space(Space::Xs),
                    ..LayoutStyle::default()
                })
                .child(line)
                .child(muted("pick-new-error", error.clone())),
            None => line,
        })
    }

    fn pick_places(&self, cx: &ViewCx, dir: &Path) -> Element<Msg> {
        let buttons = self.pick_targets().into_iter().enumerate().map(|(i, target)| {
            let key = format!("pick-place-{i}");
            let current = target.path == dir;
            let pick = button(cx, key.as_str(), target.name.to_owned())
                .align(TextAlign::Start)
                .ghost();
            pick.with_icon(icons::folder(
                format!("{key}-icon"),
                target.icon,
                self.folder_look(&target.path),
                ICON_SIZE,
            ))
            .on_press(Msg::Pick(PickMsg::Go(target.path)))
            .map_node(|node| crate::places::as_entry(cx, node, current))
        });
        Element::container("pick-places")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Xs),
                size: Size {
                    width: Dimension::Px(PLACES_WIDTH),
                    height: Dimension::Px(LIST_HEIGHT),
                },
                shrink: 0.0,
                overflow_y: Overflow::Scroll,
                // the scroll bar stands beside the buttons, not on them
                padding: Edges {
                    right: SCROLL_BAR_ROOM,
                    ..Edges::all(0.0)
                },
                ..LayoutStyle::default()
            })
            .with_children(buttons)
    }

    fn pick_list(&self, cx: &ViewCx, pick: &FolderPick) -> Element<Msg> {
        let reveal_y = pick
            .chosen
            .map_or(0.0, |i| f64::from(ROW_HEIGHT) * i as f64 - f64::from(LIST_HEIGHT) / 2.0);
        let list = virtual_list(cx, LIST_KEY, tr("Folders"), pick.len(), ROW_HEIGHT)
            .height(LIST_HEIGHT)
            .scroll_to(pick.reveal, reveal_y)
            .build(|i| {
                let Some(name) = pick.name(i) else {
                    return Element::container(format!("pick-empty-{i}"));
                };
                let selected = pick.chosen == Some(i);
                let fill = if selected { color::SELECTION } else { color::GHOST };
                Element::new(format!("pick-row-{i}"), Role::ListItem)
                    .named(name.to_owned())
                    .state(State {
                        selected,
                        ..State::default()
                    })
                    .layout(LayoutStyle {
                        align_items: Align::Center,
                        gap: 6.0,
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
                    .child(if pick.is_picture(i) {
                        icons::themed(format!("pick-row-icon-{i}"), PICTURE_ICON, ICON_SIZE)
                    } else {
                        icons::folder(
                            format!("pick-row-icon-{i}"),
                            FOLDER_ICON,
                            self.folder_look(&pick.dir.join(name)),
                            ICON_SIZE,
                        )
                    })
                    .child(Element::text(format!("pick-label-{i}"), name.to_owned()))
                    .on_pointer_down(move |p| {
                        Msg::Pick(if p.clicks >= 2 {
                            PickMsg::Enter(i)
                        } else {
                            PickMsg::Choose(i)
                        })
                    })
            })
            // Enter does not bubble, so the list hears it itself while it has the focus.
            .on_key(|key, modifiers| (key == Key::Enter).then_some(Msg::Pick(PickMsg::Key(key, modifiers))));
        let placeholder = if pick.loading {
            Some(tr("Loading..."))
        } else if pick.len() == 0 && pick.error.is_none() {
            Some(match pick.goal {
                PickGoal::Picture => tr("No folders or pictures here."),
                PickGoal::Transfer(_) | PickGoal::Extract => tr("No folders here."),
            })
        } else {
            None
        };
        let mut pane = Element::container("pick-pane").layout(LayoutStyle {
            direction: FlexDirection::Column,
            grow: 1.0,
            basis: Dimension::Px(0.0),
            ..LayoutStyle::default()
        });
        pane = match placeholder {
            Some(text) => pane.child(muted("pick-placeholder", text)),
            None => pane.child(list),
        };
        pane
    }
}
