//! The Properties dialog: tabs for the general facts, media tags, permissions, the default application and checksums.

use mykrut_core::checksum::Algorithm;
use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Role, Size, State, Style, Token, tokens::color},
    widgets::{
        ElementExt, button, checkbox, column, dialog_with_width, label, muted, progress_bar, radio_group, row, tabs,
        text_input, virtual_list,
    },
};

use crate::{
    format_util::human_size,
    i18n::{tr, trf},
    model::{FileManager, Msg},
    props::Properties,
    props_tabs::{Apps, Checksum, FileFacts, PropsMsg, PropsPage, same_digest},
};

const DIALOG_WIDTH: f32 = 520.0;
/// Every tab gets the height of the tallest usual one, so the dialog does not jump when switching.
const PAGE_MIN_HEIGHT: f32 = 300.0;
const NAME_WIDTH: f32 = 100.0;
const APP_ROW_HEIGHT: f32 = 28.0;
const APP_LIST_HEIGHT: f32 = 196.0;

pub(crate) fn line(cx: &ViewCx, key: &str, name: &str, value: &str) -> Element<Msg> {
    let name_cell = Element::container(format!("{key}-namebox"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(NAME_WIDTH),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(muted(&format!("{key}-name"), name.to_owned()));
    row(
        cx,
        key,
        Space::Md,
        [name_cell, label(&format!("{key}-value"), value.to_owned())],
    )
}

/// The folder of the item with a button that shows the item there (Nautilus' "Parent Folder").
fn location_line(cx: &ViewCx, folder: &std::path::Path) -> Element<Msg> {
    let key = "prop-location";
    let name_cell = Element::container(format!("{key}-namebox"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(NAME_WIDTH),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(muted(&format!("{key}-name"), tr("Location")));
    let value = label(&format!("{key}-value"), folder.display().to_string()).layout(LayoutStyle {
        grow: 1.0,
        basis: Dimension::Px(0.0),
        min_size: Size {
            width: Dimension::Px(0.0),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    });
    let open = button(cx, "prop-location-open", tr("Open"))
        .ghost()
        .on_press(Msg::PropsOpenLocation);
    row(cx, key, Space::Md, [name_cell, value, open])
}

fn lines(cx: &ViewCx, prefix: &str, rows: &[(String, String)]) -> Vec<Element<Msg>> {
    rows.iter()
        .enumerate()
        .map(|(i, (n, v))| line(cx, &format!("{prefix}-{i}"), n, v))
        .collect()
}

impl Properties {
    pub fn pages(&self) -> Vec<PropsPage> {
        let mut pages = vec![PropsPage::General];
        if !self.media_rows.is_empty() {
            pages.push(PropsPage::Media);
        }
        if self.chmod.is_some() {
            pages.push(PropsPage::Permissions);
        }
        if self.file.is_some() {
            pages.extend([PropsPage::OpenWith, PropsPage::Checksum]);
        }
        pages
    }
}

impl FileManager {
    fn permission_grid(cx: &ViewCx, mode: u32, mixed: u32) -> Element<Msg> {
        let rows: Vec<Element<Msg>> = [(tr("Owner"), 0o100), (tr("Group"), 0o010), (tr("Others"), 0o001)]
            .into_iter()
            .enumerate()
            .map(|(i, (who, base))| {
                let boxes =
                    [(tr("Read"), 4), (tr("Write"), 2), (tr("Execute"), 1)]
                        .into_iter()
                        .map(|(what, weight)| {
                            let bit = base * weight;
                            let text = if mixed & bit == 0 {
                                what.to_owned()
                            } else {
                                trf("{permission} (mixed)", &[("permission", what)])
                            };
                            checkbox(cx, &format!("perm-{i}-{weight}"), &text, mode & bit != 0)
                                .on_toggle(move |on| Msg::PropsMode(bit, on))
                        });
                let who_cell = Element::container(format!("perm-{i}-whobox"))
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(NAME_WIDTH),
                            height: Dimension::Auto,
                        },
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .child(muted(&format!("perm-{i}-who"), who));
                let mut cells = vec![who_cell];
                cells.extend(boxes);
                row(cx, &format!("perm-{i}"), Space::Md, cells)
            })
            .collect();
        column(cx, "perm-grid", Space::Xs, rows)
    }

    fn general_page(&self, cx: &ViewCx, props: &Properties) -> Vec<Element<Msg>> {
        let mut body = lines(cx, "prop", &props.rows);
        if let Some(folder) = props.location.as_deref().and_then(std::path::Path::parent) {
            body.insert(body.len().min(1), location_line(cx, folder));
        }
        if let Some(entry) = &props.entry {
            body.insert(0, self.props_header(cx, entry));
        }
        if let Some(c) = props.counts {
            let files = crate::i18n::trn(c.files, "{n} file", "{n} files", &[]);
            let folders = crate::i18n::trn(c.folders, "{n} folder", "{n} folders", &[]);
            let template = if props.counting {
                "{size} in {files}, {folders} (counting...)"
            } else {
                "{size} in {files}, {folders}"
            };
            let mut total = crate::i18n::trf(
                template,
                &[("size", &human_size(c.bytes)), ("files", &files), ("folders", &folders)],
            );
            if c.unreadable > 0 {
                total.push(' ');
                total.push_str(tr("(some contents unreadable)"));
            }
            body.push(line(cx, "prop-total", tr("Total size"), &total));
        } else if props.counting {
            body.push(line(cx, "prop-total", tr("Total size"), tr("counting...")));
        }
        if let Some(disk) = props.disk {
            body.push(crate::props_header::free_space(cx, disk));
        }
        body
    }

    fn permissions_page(cx: &ViewCx, props: &Properties) -> Vec<Element<Msg>> {
        let mut body = lines(cx, "own", &props.owner_rows);
        if let Some(edit) = &props.chmod {
            body.push(Self::permission_grid(cx, edit.mode(), edit.mixed()));
            if edit.single().is_none() {
                body.push(muted(
                    "props-chmod-note",
                    tr("Boxes left as they are keep each item's own permission"),
                ));
            }
            if let Some(enclosed) = props.enclosed {
                body.push(
                    checkbox(
                        cx,
                        "props-enclosed",
                        tr("Apply to enclosed files and folders"),
                        enclosed,
                    )
                    .on_toggle(|on| Msg::Props(PropsMsg::Enclosed(on))),
                );
                body.push(muted(
                    "props-enclosed-note",
                    tr("Files keep their own execute permission"),
                ));
            }
            body.push(row(
                cx,
                "props-chmod-row",
                Space::Sm,
                [button(cx, "props-chmod", tr("Apply permissions"))
                    .secondary()
                    .on_press(Msg::PropsApplyMode)],
            ));
        }
        body
    }

    fn open_with_page(cx: &ViewCx, file: &FileFacts, apps: &Apps) -> Vec<Element<Msg>> {
        let mime = file.mime.as_deref().unwrap_or("an unknown type");
        let list = virtual_list(cx, "props-apps", tr("Applications"), apps.list.len(), APP_ROW_HEIGHT)
            .height(APP_LIST_HEIGHT)
            .build(|i| {
                let Some(app) = apps.list.get(i) else {
                    return Element::container(format!("props-app-empty-{i}"));
                };
                let selected = apps.chosen == Some(i);
                let mut text = app.name.clone();
                if apps.default_id.as_deref() == Some(app.id.as_str()) {
                    text.push_str(" (default)");
                } else if app.recommended {
                    text.push_str(" (recommended)");
                }
                let fill = if selected { color::SELECTION } else { color::SURFACE };
                Element::new(format!("props-app-{i}"), Role::ListItem)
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
                            height: Dimension::Px(APP_ROW_HEIGHT),
                        },
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        fill: Some(Token::new(fill)),
                        ..Style::default()
                    })
                    .with_children(crate::openwith::app_row_content(&format!("props-app-{i}"), app, text))
                    .on_pointer_down(move |_| Msg::Props(PropsMsg::App(i)))
            });
        let current = apps.default_name().map_or_else(
            || crate::i18n::trf("No default application for {mime}", &[("mime", mime)]),
            |name| crate::i18n::trf("{app} opens {mime} files", &[("app", name), ("mime", mime)]),
        );
        let can_set = file.mime.is_some() && apps.chosen.is_some() && !apps.chosen_is_default();
        vec![
            muted("props-apps-current", current),
            list,
            row(
                cx,
                "props-apps-buttons",
                Space::Sm,
                [button(cx, "props-set-default", tr("Set as default"))
                    .secondary()
                    .disabled(!can_set)
                    .build::<Msg>()
                    .on_press(Msg::Props(PropsMsg::SetDefault))],
            ),
        ]
    }

    fn checksum_page(cx: &ViewCx, file: &FileFacts, checksum: &Checksum) -> Vec<Element<Msg>> {
        let chosen = Algorithm::ALL.iter().position(|a| *a == checksum.algorithm);
        let mut body = vec![
            radio_group(
                cx,
                "props-algo",
                tr("Algorithm"),
                Algorithm::ALL.map(Algorithm::label),
                chosen,
            )
            .horizontal()
            .on_select(|i| {
                Msg::Props(PropsMsg::Algorithm(
                    Algorithm::ALL.get(i).copied().unwrap_or(Algorithm::Sha256),
                ))
            }),
        ];
        if let Some(running) = &checksum.running {
            #[expect(clippy::cast_precision_loss, reason = "a progress fraction")]
            let fraction = if file.size == 0 {
                0.0
            } else {
                running.done as f32 / file.size as f32
            };
            body.push(muted(
                "props-sum-progress-text",
                format!(
                    "Calculating... {} of {}",
                    human_size(running.done),
                    human_size(file.size)
                ),
            ));
            body.push(progress_bar("props-sum-progress", tr("Checksum progress"), fraction));
            body.push(row(
                cx,
                "props-sum-buttons",
                Space::Sm,
                [button(cx, "props-sum-cancel", tr("Cancel"))
                    .ghost()
                    .on_press(Msg::Props(PropsMsg::CancelChecksum))],
            ));
        } else if let Some(digest) = checksum.digest() {
            body.push(
                text_input(cx, "props-sum", checksum.algorithm.label(), digest.to_owned())
                    .read_only(true)
                    .build(),
            );
            body.push(row(
                cx,
                "props-sum-buttons",
                Space::Sm,
                [button(cx, "props-sum-copy", tr("Copy"))
                    .secondary()
                    .on_press(Msg::Props(PropsMsg::CopyChecksum))],
            ));
            body.push(muted("props-compare-hint", tr("Compare with a published checksum:")));
            body.push(
                text_input(cx, "props-compare", tr("Compare with"), checksum.compare.clone())
                    .placeholder(tr("Paste a checksum"))
                    .build()
                    .on_input(|text| Msg::Props(PropsMsg::Compare(text))),
            );
            if let Some(same) = same_digest(digest, &checksum.compare) {
                let (text, tone) = if same {
                    (tr("The checksums match"), color::SUCCESS)
                } else {
                    (tr("The checksums differ"), color::DANGER)
                };
                body.push(label("props-compare-result", text).style(Style {
                    foreground: Some(Token::new(tone)),
                    ..Style::default()
                }));
            }
        } else if let Some(error) = &checksum.error {
            body.push(muted("props-sum-error", error.clone()));
            body.push(row(
                cx,
                "props-sum-buttons",
                Space::Sm,
                [button(cx, "props-sum-retry", tr("Calculate"))
                    .secondary()
                    .on_press(Msg::Props(PropsMsg::Algorithm(checksum.algorithm)))],
            ));
        }
        body
    }

    pub(crate) fn properties_dialog(&self, cx: &ViewCx, props: &Properties) -> Element<Msg> {
        let pages = props.pages();
        let page = if pages.contains(&props.page) {
            props.page
        } else {
            PropsPage::General
        };
        let content = match (page, &props.file) {
            (PropsPage::Media, _) => {
                let mut body = vec![muted("prop-media-title", props.media_title.clone())];
                body.extend(lines(cx, "media", &props.media_rows));
                body
            }
            (PropsPage::Permissions, _) => Self::permissions_page(cx, props),
            (PropsPage::OpenWith, Some(file)) => props
                .apps
                .as_ref()
                .map_or_else(Vec::new, |apps| Self::open_with_page(cx, file, apps)),
            (PropsPage::Checksum, Some(file)) => Self::checksum_page(cx, file, &props.checksum),
            _ => self.general_page(cx, props),
        };
        let mut body = Vec::new();
        if pages.len() > 1 {
            let panel = Element::container("props-page")
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    gap: cx.space(Space::Md),
                    min_size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(PAGE_MIN_HEIGHT),
                    },
                    ..LayoutStyle::default()
                })
                .with_children(content);
            let selected = pages.iter().position(|p| *p == page).unwrap_or(0);
            let labels: Vec<&str> = pages.iter().map(|p| p.label()).collect();
            body.push(tabs(cx, "props-pages", labels, selected).on_select(panel, move |i| {
                Msg::Props(PropsMsg::Page(pages.get(i).copied().unwrap_or_default()))
            }));
        } else {
            body.extend(content);
        }
        body.push(crate::dialogs::footer(
            cx,
            "props-buttons",
            [button(cx, "props-close", tr("Close"))
                .primary()
                .on_press(Msg::CloseProperties)],
        ));
        crate::dialogs::dismissable(
            dialog_with_width(cx, "properties", &props.title, DIALOG_WIDTH, body),
            Msg::CloseProperties,
        )
    }
}
