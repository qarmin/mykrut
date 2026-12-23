//! What a pane shows while it has no rows: a status page with an icon, a title, a line of help and mostly one
//! button (Nautilus' "Folder is Empty", "No Results Found", "Trash is Empty" pages).

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Overflow, Size, Style, TextAlign, Token,
        tokens::color,
    },
    widgets::{button, error_text, heading},
};

use crate::{
    errors::ListingFailure,
    i18n::{tr, trf, trn},
    icons,
    model::{FileManager, Msg},
    search::Collection,
    view::fill,
};

const ICON_SIZE: u32 = 64;
/// Help lines wrap at this width instead of running across a wide pane.
const TEXT_MAX_WIDTH: f32 = 360.0;

/// Why a pane has no rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EmptyState {
    Error(ListingFailure),
    Loading,
    /// A search runs and found nothing yet.
    Searching,
    /// The search bar is open with no query and no filter.
    SearchPrompt,
    NoResults {
        contents_searched: bool,
    },
    NoRecent,
    NoStarred,
    TrashEmpty,
    /// `hidden` items are there but hidden files are not shown.
    Folder {
        hidden: usize,
    },
}

impl FileManager {
    pub(crate) fn empty_state(&self, ti: usize) -> Option<EmptyState> {
        let tab = self.tab_at(ti);
        if tab.len() > 0 {
            return None;
        }
        if let Some(search) = &tab.search {
            return Some(match search.collection.as_ref().map(|c| c.kind) {
                Some(_) if search.searching => EmptyState::Loading,
                Some(Collection::Recent) => EmptyState::NoRecent,
                Some(Collection::Starred) => EmptyState::NoStarred,
                None if search.searching => EmptyState::Searching,
                None if search.criteria.is_empty() => EmptyState::SearchPrompt,
                None => EmptyState::NoResults {
                    contents_searched: search.criteria.contents,
                },
            });
        }
        Some(match (&tab.error, tab.loading) {
            (Some(error), _) => EmptyState::Error(error.clone()),
            (None, true) => EmptyState::Loading,
            (None, false) if crate::trash_view::is_root(&tab.current) => EmptyState::TrashEmpty,
            (None, false) => EmptyState::Folder {
                hidden: if self.show_hidden {
                    0
                } else {
                    tab.all.iter().filter(|e| e.is_hidden).count()
                },
            },
        })
    }

    /// The status page of a pane without rows, or `None` when it has rows.
    pub(crate) fn placeholder(&self, cx: &ViewCx, ti: usize) -> Option<Element<Msg>> {
        let state = self.empty_state(ti)?;
        let key = format!("t{ti}-placeholder");
        let folder_name = || {
            let current = &self.tab_at(ti).current;
            current
                .file_name()
                .map_or_else(|| current.display().to_string(), |n| n.to_string_lossy().into_owned())
        };
        let (icon, title, help, action): (Option<&str>, String, Option<String>, Option<(String, Msg)>) = match state {
            EmptyState::Error(error) => {
                let mut page = page(cx, &key);
                page = page.child(icons::themed(format!("{key}-icon"), "folder", ICON_SIZE));
                page = page.child(heading(&format!("{key}-title"), tr("This folder cannot be shown")));
                page = page.child(centered_width(error_text(&key, error.text.clone())));
                let as_root = (error.denied && !self.is_root).then(|| {
                    button(cx, format!("{key}-root"), tr("Open as root"))
                        .secondary()
                        .on_press(Msg::OpenAsRoot(self.tab_at(ti).current.clone()))
                });
                let actions = Element::container(format!("{key}-actions"))
                    .layout(LayoutStyle {
                        gap: cx.space(Space::Sm),
                        ..LayoutStyle::default()
                    })
                    .child(
                        button(cx, format!("{key}-action"), tr("Try again"))
                            .secondary()
                            .on_press(Msg::Refresh),
                    )
                    .with_children(as_root);
                page = page.child(actions);
                return Some(fill(boxed(&key, page)));
            }
            EmptyState::Loading => (None, tr("Loading...").to_owned(), None, None),
            EmptyState::Searching => (Some("search"), tr("Searching...").to_owned(), None, None),
            EmptyState::SearchPrompt => (
                Some("search"),
                trf("Search in {folder}", &[("folder", &folder_name())]),
                Some(tr("Type a name or choose a filter; subfolders are searched too").to_owned()),
                None,
            ),
            EmptyState::NoResults { contents_searched } => (
                Some("search"),
                tr("No results found").to_owned(),
                Some(tr("Try another name or fewer filters").to_owned()),
                (!contents_searched).then(|| (tr("Search file contents too").to_owned(), Msg::SearchContents(true))),
            ),
            EmptyState::NoRecent => (
                Some("recent"),
                tr("No recent files").to_owned(),
                Some(tr("Files you open appear here").to_owned()),
                None,
            ),
            EmptyState::NoStarred => (
                Some("starred"),
                tr("No starred files").to_owned(),
                Some(tr("Choose Star in the menu of a file or folder to keep it here").to_owned()),
                None,
            ),
            EmptyState::TrashEmpty => (
                Some("trash"),
                tr("Trash is empty").to_owned(),
                Some(tr("Items moved to the trash appear here").to_owned()),
                None,
            ),
            EmptyState::Folder { hidden: 0 } => (Some("folder"), tr("This folder is empty").to_owned(), None, None),
            EmptyState::Folder { hidden } => (
                Some("folder"),
                tr("This folder is empty").to_owned(),
                Some(trn(
                    hidden as u64,
                    "It holds {n} hidden item",
                    "It holds {n} hidden items",
                    &[],
                )),
                Some((tr("Show hidden files").to_owned(), Msg::ShowHidden(true))),
            ),
        };
        let mut page = page(cx, &key);
        if let Some(icon) = icon {
            page = page.child(icons::themed(format!("{key}-icon"), icon, ICON_SIZE));
        }
        page = page.child(heading(&key, title));
        if let Some(help) = help {
            page = page.child(centered_width(
                Element::text(format!("{key}-help"), help).style(
                    Style {
                        foreground: Some(Token::new(color::ON_SURFACE_MUTED)),
                        ..Style::default()
                    }
                    .text_align(TextAlign::Center),
                ),
            ));
        }
        if let Some((label, msg)) = action {
            page = page.child(button(cx, format!("{key}-action"), label).secondary().on_press(msg));
        }
        Some(fill(boxed(&key, page)))
    }
}

fn page(cx: &ViewCx, key: &str) -> Element<Msg> {
    Element::container(format!("{key}-page")).layout(LayoutStyle {
        direction: FlexDirection::Column,
        align_items: Align::Center,
        gap: cx.space(Space::Sm),
        padding: Edges::all(cx.space(Space::Md)),
        ..LayoutStyle::default()
    })
}

fn centered_width(text: Element<Msg>) -> Element<Msg> {
    text.layout(LayoutStyle {
        max_size: Size {
            width: Dimension::Px(TEXT_MAX_WIDTH),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    })
}

fn boxed(key: &str, page: Element<Msg>) -> Element<Msg> {
    Element::container(format!("{key}-box"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            justify: Justify::Center,
            align_items: Align::Center,
            // A pane squeezed smaller than the page (big text in a split, a short window under a tall bar) cuts it.
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(color::SURFACE)),
            ..Style::default()
        })
        .child(page)
}
