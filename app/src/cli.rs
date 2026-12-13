use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use zelazo::{
    protocol::Server,
    shell::{
        WindowOptions,
        cli::{self, Common, Mode},
        run_app,
    },
    test::Harness,
};

use crate::{
    icons, mock_chaos,
    model::{FileManager, Msg},
    screens,
};

pub const USAGE: &str = "usage: mykrut [DIR] [--window WxH] [--png FILE [--tree FILE] [--stats FILE]] [--stdio | --mcp | --control SOCKET] [--gui] [--debug-overlay] [--mock] [--screen ID] [--latency MS] [--fail-rate P]
  DIR           folder to open (default: home)
  --png FILE    write one screenshot of the folder without opening a window (also --tree, --stats)
  --stdio, --mcp   control protocol on stdin and stdout without a window; with --gui it drives the window
  --control SOCKET   the same protocol on a Unix socket, driving the window
  --screen ID   show a named state of the application (implies --mock); an unknown id lists them
  --latency MS  mock mode: delay every listing and file operation by about MS milliseconds
  --fail-rate P mock mode: fail the share P (0 to 1) of listings and file operations
  --mock        run on a throwaway in-memory-like sandbox (also MYKRUT_MOCK=1), touching no real data
  F12 in the window shows frame times; --debug-overlay starts with it shown";

fn start_directory(path: Option<PathBuf>) -> PathBuf {
    path.filter(|p| p.is_dir())
        .and_then(|p| p.canonicalize().ok())
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}

struct Options {
    screen: Option<String>,
}

fn value<T: std::str::FromStr>(name: &str, args: &mut impl Iterator<Item = String>) -> Result<T> {
    args.next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| anyhow!("{name} needs a valid value\n{USAGE}"))
}

fn headless(dir: &Path, common: &Common, options: &Options) -> Result<Harness<FileManager>> {
    let app = FileManager::new(dir.to_path_buf());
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
    if let Some(id) = &options.screen {
        let screen = screens::find(id)
            .ok_or_else(|| anyhow!("unknown screen {id}, the screens are:\n{}", screens::catalog()))?;
        screen.show(&mut harness, dir);
    }
    Ok(harness)
}

#[expect(clippy::print_stdout, reason = "a command line tool prints its result")]
pub fn run() -> Result<()> {
    let mut common = Common::default();
    let mut dir = None;
    let mut options = Options { screen: None };
    let (mut latency, mut fail_rate) = (0_u64, 0.0_f64);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mock" => continue,
            "--screen" => {
                options.screen = Some(value("--screen", &mut args)?);
                continue;
            }
            "--latency" => {
                latency = value("--latency", &mut args)?;
                continue;
            }
            "--fail-rate" => {
                fail_rate = value("--fail-rate", &mut args)?;
                continue;
            }
            _ => {}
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
    mock_chaos::configure(latency, fail_rate);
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
            let window = common.size.unwrap_or(app.saved_window);
            let options = WindowOptions {
                title: title.to_owned(),
                maximized: common.size.is_none() && app.saved_maximized,
                maximized_report: Some(app.window_maximized.clone()),
                control,
                debug_overlay,
                ..common.window_options()
            };
            run_app(app, options, |mut harness| {
                harness = harness.size(window.0, window.1).assets(icons::assets(shared));
                harness.runtime_mut().listen(&inbox);
                harness.runtime_mut().send(Msg::ApplyTheme);
                harness.runtime_mut().send(Msg::Refresh);
                harness.runtime_mut().send(Msg::DevicesTick);
                harness.runtime_mut().send(Msg::WindowSizeTick);
                Server::new(harness)
            })?;
        }
        Mode::Picture(picture) => {
            let text = cli::picture(headless(&dir, &common, &options)?, &picture).map_err(|e| anyhow!("{e}"))?;
            println!("{text}");
        }
        Mode::Serve(how) => {
            cli::serve(Server::new(headless(&dir, &common, &options)?), how).map_err(|e| anyhow!("{e}"))?;
        }
        Mode::Explore(_) => return Err(anyhow!("--explore is not supported yet")),
    }
    crate::mock::cleanup();
    Ok(())
}
