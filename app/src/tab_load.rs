//! Listing the folder of a tab on a worker, streamed so that a big one shows its head at once.

use std::sync::Arc;

use mykrut_core::LocalFs;
use zelazo::app::Task;

use crate::{errors::ListingFailure, model::Msg, tab::Tab};

/// How many entries of a big folder are shown before the rest has been read.
const HEAD: usize = 2000;

impl Tab {
    pub fn load(&mut self) -> Task<Msg> {
        self.quiet = None;
        self.listing_token += 1;
        self.loading = true;
        self.partial = false;
        self.selected.forget_counts();
        let (token, tab, path) = (self.listing_token, self.id, self.current.clone());
        self.changed = None;
        crate::apart::stream(path, move |path, sender| {
            sender.send(Msg::ListingBegun {
                tab,
                token,
                changed: crate::watcher::changed_at(path),
            });
            Msg::Listed {
                tab,
                token,
                result: crate::mock_chaos::gate("listing")
                    .map_err(ListingFailure::from)
                    .and_then(|()| {
                        let hidden = crate::hidden_list::HiddenNames::read(path);
                        LocalFs::list_streaming(path, HEAD, |mut chunk| {
                            hidden.mark(&mut chunk);
                            mykrut_core::trash_io::apply_deletion_times(&mut chunk);
                            sender.send(Msg::ListedChunk {
                                tab,
                                token,
                                entries: Arc::new(chunk),
                            });
                        })
                        .map(|mut listed| {
                            hidden.mark(&mut listed.entries);
                            listed
                        })
                        .map_err(|e| {
                            tracing::warn!(error = %e, "listing failed");
                            crate::errors::listing(&e)
                        })
                    })
                    .map(|mut listed| {
                        mykrut_core::trash_io::apply_deletion_times(&mut listed.entries);
                        listed.entries.extend(crate::trash_view::volume_entries(path));
                        Arc::new(listed)
                    }),
                free_space: mykrut_core::disk_space::query(path),
            }
        })
    }

    /// Lists the folder again; what is shown and selected stays until the new listing is complete.
    pub fn reload(&mut self) -> Task<Msg> {
        if self.loading || self.error.is_some() || self.search.is_some() {
            self.load()
        } else {
            self.reload_quietly()
        }
    }

    /// [`Self::load`] that keeps showing the current listing until the new one is complete (no partial head of a big
    /// folder, no "Loading" in the status bar), for changes the folder watcher saw.
    pub fn reload_quietly(&mut self) -> Task<Msg> {
        let task = self.load();
        self.quiet = Some(Vec::new());
        task
    }
}
