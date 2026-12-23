//! The bar over the files of a folder that is not a plain one: what is shown there and what can be done with all of it
//! (search, Recent, Starred, the trash). It belongs to its pane, so nothing outside the files moves when it appears.

use mykrut_core::search_filter::{DateFilter, KindFilter, SizeFilter};
use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow},
    widgets::{ElementExt, button, checkbox, dropdown, muted, text_input},
};

use crate::{
    i18n::{tr, trn},
    list_view::pane_msg,
    model::{FileManager, Msg},
    palette::BAR,
    search::{Collection, CollectionView, Search},
    text_fields::FieldMenu,
    view::fill,
};

pub const SEARCH_FIELD: &str = "search";
const SEARCH_CLOSE: &str = "search-close";
const SEARCH_KIND: &str = "search-kind";
const SEARCH_DATE: &str = "search-date";
const SEARCH_SIZE: &str = "search-size";
const SEARCH_CONTENTS: &str = "search-contents";
const COLLECTION_COUNT: &str = "collection-count";
const SEARCH_FILTERS: &str = "search-filters";
const COLLECTION_TITLE: &str = "collection-title";
const RECENT_CLEAR: &str = "recent-clear";
const TRASH_RESTORE: &str = "trash-restore";
const TRASH_EMPTY: &str = "trash-empty";
const BAR_KEY: &str = "folder-bar";
const TRASH_NOTE: &str = "trash-note";

/// Narrower than this the search field takes a line of its own.
const SEARCH_FIELD_PX: f32 = 180.0;
const KIND_WIDTH: f32 = 130.0;
const DATE_WIDTH: f32 = 140.0;
const SIZE_WIDTH: f32 = 160.0;

/// The key of `part` of the bar of pane `ti`.
pub fn key(ti: usize, part: &str) -> String {
    format!("t{ti}-{part}")
}

impl FileManager {
    pub(crate) fn folder_bar(&self, cx: &ViewCx, ti: usize) -> Option<Element<Msg>> {
        let tab = self.tab_at(ti);
        let items = match &tab.search {
            Some(search) => match &search.collection {
                Some(view) => self.collection_items(cx, ti, view),
                None => self.search_items(cx, ti, search),
            },
            None if tab.in_trash() => self.trash_items(cx, ti),
            None => return None,
        };
        let bar = Element::container(key(ti, BAR_KEY))
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Center,
                gap: cx.space(Space::Sm),
                shrink: 0.0,
                // a pane can get narrower than one button
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .with_children(items);
        let padding = Edges::symmetric(cx.space(Space::Xs), cx.space(Space::Sm));
        Some(crate::palette::surface(bar, BAR, padding))
    }

    fn close_button(&self, cx: &ViewCx, ti: usize) -> Element<Msg> {
        button(cx, key(ti, SEARCH_CLOSE), tr("Close"))
            .ghost()
            .on_press(pane_msg(ti == self.active, ti, Msg::SearchClose))
    }

    fn collection_items(&self, cx: &ViewCx, ti: usize, view: &CollectionView) -> Vec<Element<Msg>> {
        let count = self.tab_at(ti).len();
        let clear = (view.kind == Collection::Recent).then(|| {
            let clear = Msg::Recent(crate::recent_edit::RecentMsg::Clear);
            button(cx, key(ti, RECENT_CLEAR), tr("Clear list"))
                .secondary()
                .disabled(count == 0)
                .on_press(pane_msg(ti == self.active, ti, clear))
                .destructive()
        });
        let mut items = vec![
            fill(muted(&key(ti, COLLECTION_TITLE), view.kind.title()).ellipsis()),
            muted(
                &key(ti, COLLECTION_COUNT),
                trn(count as u64, "{n} file", "{n} files", &[]),
            ),
        ];
        items.extend(clear);
        items.push(self.close_button(cx, ti));
        items
    }

    fn trash_items(&self, cx: &ViewCx, ti: usize) -> Vec<Element<Msg>> {
        let tab = self.tab_at(ti);
        let active = ti == self.active;
        vec![
            fill(muted(&key(ti, TRASH_NOTE), tr("Items in the trash")).ellipsis()),
            button(cx, key(ti, TRASH_RESTORE), tr("Restore"))
                .secondary()
                .disabled(tab.selected.is_empty())
                .on_press(pane_msg(active, ti, Msg::RestoreSelected)),
            button(cx, key(ti, TRASH_EMPTY), tr("Empty trash"))
                .secondary()
                .disabled(tab.len() == 0 && crate::trash_view::is_root(&tab.current))
                .on_press(pane_msg(active, ti, Msg::EmptyTrash))
                .destructive(),
        ]
    }

    fn search_items(&self, cx: &ViewCx, ti: usize, search: &Search) -> Vec<Element<Msg>> {
        let active = ti == self.active;
        let field = text_input(
            cx,
            &key(ti, SEARCH_FIELD),
            tr("Search in this folder and below"),
            search.criteria.query.clone(),
        )
        .build()
        .with_menu()
        .on_input(move |text| pane_msg(active, ti, Msg::SearchEdited(text)))
        .on_submit(move |_| pane_msg(active, ti, Msg::SearchToResults))
        .on_key(move |key, _| (key == Key::Down).then(|| pane_msg(active, ti, Msg::SearchToResults)));
        let field = field.map_node(|mut node| {
            node.layout.grow = 1.0;
            node.layout.basis = Dimension::Px(SEARCH_FIELD_PX);
            node.layout.min_size.width = Dimension::Px(0.0);
            node
        });
        let filters = [
            field,
            dropdown(
                cx,
                &key(ti, SEARCH_KIND),
                tr("Type"),
                &KindFilter::ALL.map(|k| tr(k.label()).to_owned()),
                search.kind_menu,
                KIND_WIDTH,
                move |input| pane_msg(active, ti, Msg::SearchKind(input)),
            ),
            dropdown(
                cx,
                &key(ti, SEARCH_DATE),
                tr("Modified"),
                &DateFilter::ALL.map(|d| tr(d.label()).to_owned()),
                search.date_menu,
                DATE_WIDTH,
                move |input| pane_msg(active, ti, Msg::SearchDate(input)),
            ),
            dropdown(
                cx,
                &key(ti, SEARCH_SIZE),
                tr("Size"),
                &SizeFilter::ALL.map(|s| tr(s.label()).to_owned()),
                search.size_menu,
                SIZE_WIDTH,
                move |input| pane_msg(active, ti, Msg::SearchSize(input)),
            ),
            checkbox(cx, &key(ti, SEARCH_CONTENTS), tr("Contents"), search.criteria.contents)
                .on_toggle(move |on| pane_msg(active, ti, Msg::SearchContents(on))),
        ];
        let filters = Element::container(key(ti, SEARCH_FILTERS))
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Center,
                wrap: true,
                overflow_x: Overflow::Clip,
                gap: cx.space(Space::Sm),
                ..LayoutStyle::default()
            })
            .with_children(filters);
        // the filters wrap in a narrow pane, the button stays at its end
        vec![fill(filters), self.close_button(cx, ti)]
    }
}
