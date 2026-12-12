use zelazo::app::Element;
use zelazo::ir::{Align, FlexDirection, Justify, LayoutStyle};
use zelazo::widgets::{error_text, muted};

use crate::model::{FileManager, Msg};
use crate::view::fill;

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
            (None, true) => muted(&key, "Loading..."),
            (None, false) => muted(&key, "This folder is empty"),
        };
        let centered = Element::container(format!("{key}-box"))
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                justify: Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .child(text);
        Some(fill(centered))
    }
}
