//! The row of tab labels over the files: the active one shares its fill with what lies below it and carries an accent
//! line, the others lie on the darker strip.

use zelazo::{
    app::{Element, Space, ViewCx},
    ir::{
        Align, Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Position, Role, Size, State, Style, Token,
        tokens::{color, radius, typography},
    },
    widgets::{row, with_tooltip},
};

use crate::{
    i18n::tr,
    icons,
    model::{FileManager, Msg},
    palette::{BAR, ROW, SIDEBAR, STROKE_RADIUS, surface},
    tab::ViewMode,
};

/// The + at the end of the tab strip.
pub const NEW_TAB_BUTTON: &str = "new-tab-button";
/// A long folder name loses its middle past this width instead of pushing the other tabs away.
const TAB_LABEL_MAX: f32 = 200.0;
const TAB_PADDING_Y: f32 = 6.0;
const ACCENT_LINE_PX: f32 = 2.0;
/// Squares the lower corners of the active tab, so it runs into what is below.
const FOOT_PX: f32 = 8.0;
const TAB_ICON_PX: u32 = 16;
const CLOSE_ICON_PX: u32 = 12;
const CLOSE_PADDING: f32 = 2.0;

fn tab_style(selected: bool, front: &'static str) -> Style {
    Style {
        fill: Some(Token::new(if selected { front } else { color::GHOST })),
        radius: Some(Token::new(radius::SM)),
        foreground: Some(Token::new(if selected {
            color::ON_SURFACE
        } else {
            color::ON_SURFACE_MUTED
        })),
        ..Style::default()
    }
}

/// A band across the tab, at its top or bottom.
fn band(key: String, top: bool, height: f32, side: f32, fill: &'static str) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: top.then_some(0.0),
                bottom: (!top).then_some(0.0),
                left: Some(side),
                right: Some(side),
            },
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(fill)),
            radius: top.then(|| Token::new(STROKE_RADIUS)),
            ..Style::default()
        })
}

/// A tab released at `d.x` from its own left edge lands where that point falls in the strip.
fn tab_drop_handler(
    from: usize,
    spans: Vec<(f32, f32)>,
) -> impl Fn(zelazo::app::DragMove) -> Msg + Send + Sync + 'static {
    move |d| {
        let x = spans.get(from).map_or(0.0, |s| s.0) + d.x;
        let to = spans
            .iter()
            .position(|&(start, width)| x < start + width)
            .unwrap_or_else(|| spans.len().saturating_sub(1));
        Msg::MoveTab { from, to }
    }
}

impl FileManager {
    /// Where each tab starts and how wide it is, from the last layout (empty before the first frame).
    fn tab_spans(&self, cx: &ViewCx) -> Vec<(f32, f32)> {
        let gap = cx.space(Space::Xs);
        let mut x = 0.0;
        (0..self.tabs.len())
            .map(|i| {
                let width = cx.size(&format!("tab-{i}")).map_or(0.0, |s| s.width);
                let span = (x, width);
                x += width + gap;
                span
            })
            .collect()
    }

    /// The icon of what the tab shows: its folder's own, or that of Recent or Starred.
    pub(crate) fn tab_icon(&self, key: String, tab: &crate::tab::Tab, size: u32) -> Element<Msg> {
        match tab.collection() {
            Some(list) => icons::themed(key, list.icon(), size),
            None => self.folder_icon(key, &tab.current, size),
        }
    }

    fn tab_label(&self, cx: &ViewCx, i: usize, tab: &crate::tab::Tab, front: &'static str) -> Element<Msg> {
        let selected = i == self.active;
        let key = format!("tab-{i}");
        let close_key = format!("{key}-close");
        let mut style = tab_style(selected, front);
        if self.drop_tab == Some(i) && !selected {
            style.border = Some(Token::new(color::ACCENT));
        }
        // the active tab and the one under the pointer show their button; the others keep its place
        let close_shown = selected || cx.is_hovered(&key) || cx.is_hovered(&close_key);
        let close_px = CLOSE_ICON_PX as f32 + 2.0 * CLOSE_PADDING;
        let close = Element::new(close_key.as_str(), Role::Button)
            .named(tr("Close tab"))
            .layout(LayoutStyle {
                padding: Edges::all(CLOSE_PADDING),
                size: Size {
                    width: Dimension::Px(close_px),
                    height: Dimension::Px(close_px),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(color::GHOST)),
                radius: Some(Token::new(radius::SM)),
                ..Style::default()
            })
            .with_children(close_shown.then(|| icons::mono(format!("{key}-close-icon"), "close", CLOSE_ICON_PX)))
            .on_press(Msg::CloseTab(i));
        let name = self.tab_title(tab);
        let title = Element::text(format!("{key}-label"), name.clone())
            .ellipsis_middle()
            .map_node(|mut n| {
                n.layout.max_size.width = Dimension::Px(TAB_LABEL_MAX);
                n.style.typography = selected.then(|| Token::new(typography::STRONG));
                n
            });
        let marks = selected.then(|| {
            [
                band(format!("{key}-foot"), false, FOOT_PX, 0.0, front),
                band(
                    format!("{key}-mark"),
                    true,
                    ACCENT_LINE_PX,
                    FOOT_PX / 2.0,
                    color::ACCENT,
                ),
            ]
        });
        Element::new(key.as_str(), Role::Tab)
            .named(name)
            .state(State {
                selected,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                align_items: Align::Center,
                gap: cx.space(Space::Xs),
                padding: Edges {
                    top: TAB_PADDING_Y,
                    bottom: TAB_PADDING_Y,
                    left: cx.space(Space::Md),
                    right: TAB_PADDING_Y,
                },
                ..LayoutStyle::default()
            })
            .style(style)
            .with_children(marks.into_iter().flatten())
            .child(self.tab_icon(format!("{key}-icon"), tab, TAB_ICON_PX))
            .child(title)
            .child(close)
            .on_press(Msg::SelectTab(i))
            .on_hover(move |over| Msg::TabHover { tab: i, over })
            .on_drag(|_| Msg::Nop)
            .on_drop(tab_drop_handler(i, self.tab_spans(cx)))
            .on_middle_press(move |_| Msg::CloseTab(i))
            .on_context_menu(move |p| Msg::TabMenu(p.window_x, p.window_y, i))
    }

    /// The fill of what is right below the strip: a bar or the column headers, else the files themselves.
    fn below_tabs(&self) -> &'static str {
        let tab = self.tab();
        let bar = self.is_root || self.split.is_some() || tab.search.is_some() || tab.in_trash();
        if bar || tab.mode == ViewMode::List {
            BAR
        } else {
            // not `SURFACE`, which is blue on a selected node
            ROW
        }
    }

    /// Nothing while there is only one tab, or only the two of a split view, whose panes name their folders.
    pub(crate) fn tab_strip(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let in_sight = if self.split.is_some() { 2 } else { 1 };
        if self.tabs.len() <= in_sight {
            return None;
        }
        let front = self.below_tabs();
        let mut items: Vec<Element<Msg>> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| self.tab_label(cx, i, tab, front))
            .collect();
        // not a toolbar-sized button: the strip keeps the height of its tabs
        let plus = Element::new(NEW_TAB_BUTTON, Role::Button)
            .named(tr("New tab"))
            .layout(LayoutStyle {
                padding: Edges::all(6.0),
                ..LayoutStyle::default()
            })
            .style(tab_style(false, front))
            .child(icons::mono::<Msg>(format!("{NEW_TAB_BUTTON}-icon"), "add", 16))
            .on_press(Msg::NewTab);
        items.push(with_tooltip(cx, NEW_TAB_BUTTON, plus, tr("New tab").to_owned()));
        let (xs, sm) = (cx.space(Space::Xs), cx.space(Space::Sm));
        let strip = row(cx, "tab-strip", Space::Xs, items)
            .map_node(|mut node| {
                node.role = Role::TabList;
                node.layout.overflow_x = Overflow::Clip;
                node
            })
            .on_pinch(|pinch| Msg::TabWheel(pinch.scale))
            .wheel_zooms();
        let padding = Edges {
            top: xs,
            bottom: 0.0,
            left: sm,
            right: sm,
        };
        Some(surface(strip, SIDEBAR, padding))
    }
}
