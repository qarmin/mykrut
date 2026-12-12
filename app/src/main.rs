mod actions;
mod archive;
mod band;
mod bookmarks;
mod bulk;
mod cli;
mod default_app;
mod devices;
mod dialogs;
mod file_actions;
mod format_util;
mod fs_atomic;
mod grid_view;
mod icon_files;
mod icons;
mod list_view;
mod listing;
mod logging;
mod menu;
mod mock;
mod model;
mod msg;
mod nav;
mod openwith;
mod places;
mod props;
mod remote;
mod search;
mod selection;
mod settings;
mod settings_ui;
mod tab;
mod tab_mgmt;
mod thumbs;
mod transfer;
mod undo;
mod view;
mod watcher;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_ops;

#[cfg(test)]
mod tests_band;
#[cfg(test)]
mod tests_edge;
#[cfg(test)]
mod tests_explore;
#[cfg(test)]
mod tests_features;
#[cfg(test)]
mod tests_grid;

#[cfg(test)]
mod perf;

use anyhow::Result;
use tracing::info;

fn main() -> Result<()> {
    if mock::requested() {
        mock::enter()?;
    }
    logging::init();
    let _panic_guard = logging::install_panic_hook();
    info!(
        version = env!("CARGO_PKG_VERSION"),
        pid = std::process::id(),
        "mykrut starting"
    );
    cli::run()
}
