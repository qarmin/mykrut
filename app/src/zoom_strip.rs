//! The strokes at the right end of the status bar: one bar per item size, growing with it, the nearest one lit.

use zelazo::{
    app::{Element, Key, ViewCx},
    ir::{
        Align, Dimension, FlexDirection, Justify, LayoutStyle, Role, Size, State, Style, Token, Value,
        tokens::{color, radius},
    },
    widgets::with_tooltip,
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    tab::ViewMode,
    view::{ITEM_SIZE_RANGE, ROW_HEIGHT, ROW_HEIGHT_RANGE},
};

pub const STRIP: &str = "zoom";
pub const STEPS: usize = 7;
pub const ROW_LEVELS: [f32; STEPS] = [
    ROW_HEIGHT_RANGE.0,
    24.0,
    ROW_HEIGHT,
    34.0,
    40.0,
    48.0,
    ROW_HEIGHT_RANGE.1,
];
pub const ITEM_LEVELS: [f32; STEPS] = [
    ITEM_SIZE_RANGE.0,
    80.0,
    96.0,
    crate::settings::DEFAULT_GRID_PX as f32,
    160.0,
    200.0,
    ITEM_SIZE_RANGE.1,
];

const BAR_WIDTH: f32 = 8.0;
const BAR_GAP: f32 = 3.0;
const FIRST_BAR: f32 = 6.0;
const BAR_GROWTH: f32 = 2.0;
const HEIGHT: f32 = 22.0;

pub fn bar_key(step: usize) -> String {
    format!("{STRIP}-bar-{step}")
}

pub fn nearest(levels: &[f32], value: f32) -> usize {
    levels
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
        .map_or(0, |(step, _)| step)
}

/// The level after (`up`) or before `value`, which may lie between two; the last one when there is none further.
fn next_level(levels: &[f32], value: f32, up: bool) -> f32 {
    let further = if up {
        levels.iter().find(|&&level| level > value)
    } else {
        levels.iter().rev().find(|&&level| level < value)
    };
    further.copied().unwrap_or(value)
}

fn level_for_key(levels: &[f32], value: f32, key: Key) -> Option<f32> {
    match key {
        Key::Right | Key::Up | Key::PageUp => Some(next_level(levels, value, true)),
        Key::Left | Key::Down | Key::PageDown => Some(next_level(levels, value, false)),
        Key::Home => levels.first().copied(),
        Key::End => levels.last().copied(),
        _ => None,
    }
}

/// Keys the focused strip handles itself, so the shortcuts of the window must leave them alone.
pub fn takes(key: Key) -> bool {
    level_for_key(&ROW_LEVELS, ROW_HEIGHT, key).is_some()
}

impl FileManager {
    fn zoom_level(&self) -> (f32, &'static [f32; STEPS]) {
        match self.tab().mode {
            ViewMode::List | ViewMode::Compact => (self.row_px, &ROW_LEVELS),
            ViewMode::Grid => (self.item_size as f32, &ITEM_LEVELS),
        }
    }

    pub(crate) fn turn_zoom_wheel(&mut self, scale: f32) {
        let notches = self.zoom_wheel.turn(scale);
        for _ in 0..notches.unsigned_abs() {
            let (value, levels) = self.zoom_level();
            let level = next_level(levels, value, notches > 0);
            self.apply_zoom(&Msg::SetZoom(level));
        }
    }

    pub(crate) fn zoom_strip(&self, cx: &ViewCx) -> Element<Msg> {
        let (value, levels) = self.zoom_level();
        let name = match self.tab().mode {
            ViewMode::List | ViewMode::Compact => tr("Row height"),
            ViewMode::Grid => tr("Item size"),
        };
        let lit = nearest(levels, value);
        let strip = Element::new(STRIP, Role::Slider)
            .named(name)
            .state(State {
                value: Some(Value::Number(f64::from(value))),
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                radius: Some(Token::new(radius::SM)),
                ..Style::default()
            })
            .on_key(move |key, _| level_for_key(levels, value, key).map(Msg::SetZoom))
            .on_pinch(|pinch| Msg::ZoomWheel(pinch.scale))
            .wheel_zooms()
            .with_children((0..STEPS).map(|step| bar(step, levels, step == lit)));
        with_tooltip(cx, STRIP, strip, format!("{name} (Ctrl+wheel)"))
    }
}

/// One bar in a slot of the full height, so the short ones are as easy to hit as the tall ones.
fn bar(step: usize, levels: &'static [f32; STEPS], lit: bool) -> Element<Msg> {
    let size = |width: f32, height: f32| Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    };
    let level_at = move |x: f32| {
        let slot = (step as f32 + x / (BAR_WIDTH + BAR_GAP)).max(0.0) as usize;
        Msg::SetZoom(levels.get(slot).or(levels.last()).copied().unwrap_or(ROW_HEIGHT))
    };
    let key = bar_key(step);
    let stroke = Element::container(format!("{key}-stroke"))
        .layout(LayoutStyle {
            size: size(BAR_WIDTH, FIRST_BAR + step as f32 * BAR_GROWTH),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(
            Style {
                fill: Some(Token::new(if lit { color::ACCENT } else { color::BORDER })),
                radius: Some(Token::new(crate::palette::STROKE_RADIUS)),
                ..Style::default()
            }
            .part(),
        );
    Element::container(key)
        .layout(LayoutStyle {
            size: size(BAR_WIDTH + BAR_GAP, HEIGHT),
            align_items: Align::Center,
            justify: Justify::Center,
            direction: FlexDirection::Row,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .on_pointer_down(move |press| level_at(press.x))
        .on_drag(move |drag| level_at(drag.x))
        .child(stroke)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_grow_and_hold_the_default_sizes() {
        for levels in [ROW_LEVELS, ITEM_LEVELS] {
            assert!(levels.windows(2).all(|pair| pair[0] < pair[1]), "{levels:?}");
        }
    }

    #[test]
    fn a_size_between_two_levels_lights_the_nearer_bar_and_steps_to_its_neighbors() {
        assert_eq!(nearest(&ROW_LEVELS, 28.0), 2);
        assert_eq!(nearest(&ROW_LEVELS, 30.0), 2);
        assert_eq!(nearest(&ROW_LEVELS, 33.0), 3);
        assert_eq!(next_level(&ROW_LEVELS, 30.0, true), 34.0);
        assert_eq!(next_level(&ROW_LEVELS, 30.0, false), 28.0);
        assert_eq!(next_level(&ROW_LEVELS, 56.0, true), 56.0);
        assert_eq!(next_level(&ROW_LEVELS, 20.0, false), 20.0);
    }
}
