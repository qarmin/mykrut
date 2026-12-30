//! The quick preview dialog: a picture, a text, what an archive or a folder holds, or the facts about any other file.

use zelazo::{
    app::{Element, Key, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, Style, Token,
        tokens::{color, radius, typography},
    },
    widgets::{button, column, dialog_with_width, label, muted, row, virtual_list},
};

use crate::{
    contents::{Contents, Item},
    format_util::{display_name, human_size},
    i18n::{tr, tr_owned, trf},
    icons,
    model::{FileManager, Msg},
    preview::{Body, Facts, Preview},
    thumbs::Ready,
    view::fill,
};

const DIALOG_WIDTH: f32 = 720.0;
const SHOWN_PX: (f32, f32) = (680.0, 440.0);
const COVER_PX: (f32, f32) = (220.0, 220.0);
const LIST_HEIGHT: f32 = 420.0;
const ITEM_HEIGHT: f32 = 26.0;
const LIST_BORDER: f32 = 2.0;
const INDENT_PX: f32 = 18.0;
const ITEM_ICON_PX: u32 = 18;
const FACTS_ICON_PX: u32 = 96;
const FACT_NAME_WIDTH: f32 = 110.0;
const BODY_KEY: &str = "preview-shown";

fn picture(key: &str, ready: &Ready, room: (f32, f32)) -> Element<Msg> {
    let scale = (room.0 / ready.width as f32).min(room.1 / ready.height as f32).min(1.0);
    Element::image(key, ready.source.clone()).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px((ready.width as f32 * scale).round().max(1.0)),
            height: Dimension::Px((ready.height as f32 * scale).round().max(1.0)),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

fn text_page(cx: &ViewCx, text: &str) -> Element<Msg> {
    let page = label(BODY_KEY, text.to_owned()).map_node(|mut n| {
        n.style.typography = Some(Token::new(typography::MONO));
        n
    });
    Element::container("preview-text")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(cx.space(Space::Sm)),
            max_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(SHOWN_PX.1),
            },
            overflow_y: Overflow::Scroll,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(crate::palette::ROW_ALT)),
            border: Some(Token::new(color::BORDER)),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        })
        .child(page)
}

fn item_row(cx: &ViewCx, i: usize, item: &Item) -> Element<Msg> {
    let key = format!("preview-item-{i}");
    let icon = if item.dir {
        "folder"
    } else {
        mykrut_core::mime_db::mime_by_name(&item.name).map_or("file-generic", mykrut_core::icon_map::icon_for_mime)
    };
    let size = if item.dir { String::new() } else { human_size(item.size) };
    let side = cx.space(Space::Sm);
    Element::new(key.clone(), Role::ListItem)
        .named(item.name.clone())
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            gap: cx.space(Space::Sm),
            padding: Edges {
                left: item.depth as f32 * INDENT_PX + side,
                right: 2.0 * side,
                ..Edges::all(0.0)
            },
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(ITEM_HEIGHT),
            },
            ..LayoutStyle::default()
        })
        .child(icons::themed(format!("{key}-icon"), icon, ITEM_ICON_PX))
        .child(fill(
            label(&format!("{key}-name"), display_name(&item.name).into_owned()).ellipsis_middle(),
        ))
        .child(muted(&format!("{key}-size"), size))
}

fn contents_page(cx: &ViewCx, contents: &Contents) -> Element<Msg> {
    let count = crate::tab_status::count_contents(contents.folders, contents.files);
    let mut summary = format!("{count} ({})", human_size(contents.bytes));
    if contents.more {
        summary = trf("The first {count}", &[("count", &summary)]);
    }
    let list = virtual_list(cx, "preview-list", tr("Contents"), contents.items.len(), ITEM_HEIGHT)
        .height(LIST_HEIGHT.min((contents.items.len().max(1) as f32).mul_add(ITEM_HEIGHT, LIST_BORDER)))
        .build(|i| match contents.items.get(i) {
            Some(item) => item_row(cx, i, item),
            None => Element::container(format!("preview-item-empty-{i}")),
        });
    column(cx, BODY_KEY, Space::Sm, [muted("preview-summary", summary), list])
}

fn facts_page(cx: &ViewCx, facts: &Facts) -> Element<Msg> {
    let picture = match &facts.cover {
        Some(cover) => picture("preview-cover", cover, COVER_PX),
        None => icons::themed("preview-icon", facts.icon, FACTS_ICON_PX),
    };
    let rows = facts.rows.iter().enumerate().map(|(i, (name, value))| {
        let key = format!("preview-fact-{i}");
        let name = Element::container(format!("{key}-namebox"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(FACT_NAME_WIDTH),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(muted(&format!("{key}-name"), tr_owned(name)));
        row(
            cx,
            &key,
            Space::Sm,
            [name, fill(label(&format!("{key}-value"), value.clone()))],
        )
    });
    let rows = fill(column(cx, "preview-facts", Space::Sm, rows));
    row(cx, BODY_KEY, Space::Lg, [picture, rows])
}

impl FileManager {
    pub(crate) fn preview_dialog(cx: &ViewCx, preview: &Preview) -> Element<Msg> {
        let name = preview
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let body = match &preview.body {
            None => muted(BODY_KEY, tr("Loading...")),
            Some(Body::Text(text)) => text_page(cx, text),
            Some(Body::Image(ready)) => picture(BODY_KEY, ready, SHOWN_PX).map_node(|mut node| {
                node.layout.align_self = Some(Align::Center);
                node
            }),
            Some(Body::Contents(contents)) => contents_page(cx, contents),
            Some(Body::Facts(facts)) => facts_page(cx, facts),
        };
        let footer = crate::dialogs::footer(
            cx,
            "preview-buttons",
            [
                button(cx, "preview-open", tr("Open"))
                    .secondary()
                    .on_press(Msg::OpenPreviewed),
                button(cx, "preview-close", tr("Close"))
                    .primary()
                    .on_press(Msg::ClosePreview),
            ],
        );
        crate::dialog_fit::fitted(dialog_with_width(cx, "preview", &name, DIALOG_WIDTH, [body, footer])).on_key(
            |key, _| match key {
                Key::Escape | Key::Space => Some(Msg::ClosePreview),
                Key::Left | Key::Up => Some(Msg::StepPreview(true)),
                Key::Right | Key::Down => Some(Msg::StepPreview(false)),
                _ => None,
            },
        )
    }
}
