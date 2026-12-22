use zelazo::{
    app::Element,
    ir::{Align, FlexDirection, Justify, LayoutStyle, Overflow},
    widgets::{error_text, muted},
};

use crate::{
    i18n::tr,
    model::{FileManager, Msg},
    view::fill,
};

impl FileManager {
    /// What a pane shows instead of its rows while there are none: the listing error, the loading note or the empty note.
    pub(crate) fn placeholder(&self, ti: usize) -> Option<Element<Msg>> {
        let tab = self.tab_at(ti);
        if tab.len() > 0 || tab.search.is_some() {
            return None;
        }
        let key = format!("t{ti}-placeholder");
        let text = match (&tab.error, tab.loading) {
            (Some(error), _) => error_text(&key, error.clone()),
            (None, true) => muted(&key, tr("Loading...")),
            (None, false) => muted(&key, tr("This folder is empty")),
        };
        let centered = Element::container(format!("{key}-box"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                justify: Justify::Center,
                align_items: Align::Center,
                // A pane squeezed narrower than one word (big text in a split) cuts the note.
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(text);
        Some(fill(centered))
    }
}
