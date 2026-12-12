use std::path::PathBuf;

use anyhow::{Result, anyhow};
use zelazo::protocol::Server;
use zelazo::shell::cli::{self, Common, Mode};
use zelazo::shell::{WindowOptions, run_app};
use zelazo::test::Harness;

use crate::icons;
use crate::model::{FileManager, Msg};

pub const USAGE: &str = "usage: mykrut [DIR] [--window WxH] [--png FILE [--tree FILE] [--stats FILE]] [--stdio | --mcp | --control SOCKET] [--gui] [--debug-overlay] [--mock]
  DIR           folder to open (default: home)
  --png FILE    write one screenshot of the folder without opening a window (also --tree, --stats)
  --stdio, --mcp   control protocol on stdin and stdout without a window; with --gui it drives the window
  --control SOCKET   the same protocol on a Unix socket, driving the window
  --mock        run on a throwaway in-memory-like sandbox (also MYKRUT_MOCK=1), touching no real data
  F12 in the window shows frame times; --debug-overlay starts with it shown";

fn start_directory(path: Option<PathBuf>) -> PathBuf {
    path.filter(|p| p.is_dir())
        .and_then(|p| p.canonicalize().ok())
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn headless(dir: PathBuf, common: &Common) -> Harness<FileManager> {
    let app = FileManager::new(dir);
    let (inbox, shared) = (app.inbox.clone(), app.thumbs.shared.clone());
    let (width, height) = common.size.unwrap_or((1100, 700));
    let theme = crate::settings_ui::theme_for(app.dark_theme);
    let mut harness = Harness::new(app)
        .theme(theme)
        .size(width, height)
        .listen(&inbox)
        .assets(icons::assets(shared));
    harness.send(Msg::Refresh);
    harness.settle();
    harness
}

#[expect(clippy::print_stdout, reason = "a command line tool prints its result")]
pub fn run() -> Result<()> {
    let mut common = Common::default();
    let mut dir = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--mock" {
            continue;
        }
        if arg.starts_with("--") || arg == "-h" {
            if !common.take(&arg, &mut args).map_err(|e| anyhow!("{e}"))? {
                return Err(anyhow!("unknown option {arg}\n{USAGE}"));
            }
        } else {
            dir = Some(PathBuf::from(arg));
        }
    }
    if common.help {
        println!("{USAGE}");
        return Ok(());
    }
    let dir = start_directory(dir);
    match common.mode().map_err(|e| anyhow!("{e}"))? {
        Mode::Window { control, debug_overlay } => {
            let app = FileManager::new(dir);
            let title = match (crate::mock::is_mock(), app.is_root) {
                (true, _) => "mykrut - MOCK MODE (no real data)",
                (false, true) => "mykrut (root)",
                (false, false) => "mykrut",
            };
            let inbox = app.inbox.clone();
            let shared = app.thumbs.shared.clone();
            let options = WindowOptions {
                title: title.to_owned(),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(app, options, |mut harness| {
                harness = harness.assets(icons::assets(shared));
                harness.runtime_mut().listen(&inbox);
                harness.runtime_mut().send(Msg::ApplyTheme);
                harness.runtime_mut().send(Msg::Refresh);
                harness.runtime_mut().send(Msg::DevicesTick);
                Server::new(harness)
            })?;
        }
        Mode::Picture(picture) => {
            let text = cli::picture(headless(dir, &common), &picture).map_err(|e| anyhow!("{e}"))?;
            println!("{text}");
        }
        Mode::Serve(how) => cli::serve(Server::new(headless(dir, &common)), how).map_err(|e| anyhow!("{e}"))?,
        Mode::Explore(_) => return Err(anyhow!("--explore is not supported yet")),
    }
    crate::mock::cleanup();
    Ok(())
}
