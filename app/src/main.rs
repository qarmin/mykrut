mod actions;
mod archive;
mod bookmarks;
mod bulk;
mod default_app;
mod devices;
mod dialogs;
mod format_util;
mod grid_view;
mod icon_files;
mod icons;
mod fs_atomic;
mod list_view;
mod listing;
mod logging;
mod menu;
mod model;
mod msg;
mod nav;
mod openwith;
mod places;
mod props;
mod search;
mod selection;
mod settings;
mod settings_ui;
mod tab;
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
mod tests_grid;
#[cfg(test)]
mod tests_features;

#[cfg(test)]
mod perf;

use std::path::PathBuf;

use anyhow::Result;
use model::{FileManager, Msg};
use tracing::info;
use zelazo_protocol::Server;
use zelazo_shell::{WindowOptions, run_app};

fn start_directory() -> PathBuf {
    std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .and_then(|p| p.canonicalize().ok())
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn main() -> Result<()> {
    logging::init();
    let _panic_guard = logging::install_panic_hook();
    info!(version = env!("CARGO_PKG_VERSION"), pid = std::process::id(), "mykrut starting");

    let app = FileManager::new(start_directory());
    let inbox = app.inbox.clone();
    let options = WindowOptions { title: "mykrut".to_owned(), ..WindowOptions::default() };
    let shared = app.thumbs.shared.clone();
    run_app(app, options, |mut harness| {
        harness = harness.assets(icons::assets(shared));
        harness.runtime_mut().listen(&inbox);
        harness.runtime_mut().send(Msg::ApplyTheme);
        harness.runtime_mut().send(Msg::Refresh);
        harness.runtime_mut().send(Msg::DevicesTick);
        Server::new(harness)
    })?;
    Ok(())
}
