mod bookmarks;
mod format_util;
mod fs_atomic;
mod listing;
mod logging;
mod model;
mod places;
mod settings;
mod view;

#[cfg(test)]
mod tests;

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
    let options = WindowOptions { title: "mykrut".to_owned(), ..WindowOptions::default() };
    run_app(app, options, |mut harness| {
        harness.runtime_mut().send(Msg::Refresh);
        Server::new(harness)
    })?;
    Ok(())
}
