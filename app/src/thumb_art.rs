use zelazo::{
    app::Element,
    ir::{Align, Dimension, Justify, LayoutStyle, Size},
};

use crate::{
    icons::{self, Marks},
    thumbs::Ready,
};

/// The thumbnail fitted into a `size` square (aspect kept), with the emblems of `marks` over it.
pub fn fitted<Msg>(key: &str, ready: &Ready, size: u32, marks: Marks<'_>) -> Element<Msg> {
    let scale = (size as f32 / ready.width as f32).min(size as f32 / ready.height as f32);
    let (w, h) = (
        (ready.width as f32 * scale).round().max(1.0),
        (ready.height as f32 * scale).round().max(1.0),
    );
    let layout = LayoutStyle {
        size: Size {
            width: Dimension::Px(w),
            height: Dimension::Px(h),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    let picture = Element::image(format!("{key}-thumb"), ready.source.clone());
    if !marks.starred && !marks.pinned {
        return picture.layout(layout);
    }
    let star = marks
        .starred
        .then(|| icons::star_over(format!("{key}-thumb-star"), w as u32));
    let pin = marks
        .pinned
        .then(|| icons::pin_over(format!("{key}-thumb-pin"), w as u32));
    Element::container(format!("{key}-thumbbox"))
        .layout(layout.clone())
        .with_children([picture.layout(layout)].into_iter().chain(star).chain(pin))
}

/// [`fitted`] centered in a `size` square, so a row with a thumbnail lines up with rows that have an icon.
pub fn squared<Msg>(key: &str, ready: &Ready, size: u32, marks: Marks<'_>) -> Element<Msg> {
    Element::container(format!("{key}-thumbslot"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size as f32),
                height: Dimension::Px(size as f32),
            },
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(fitted(key, ready, size, marks))
}
