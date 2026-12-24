use std::path::{Path, PathBuf};

use thiserror::Error;
use zelazo::{
    film::FilmError,
    protocol::Server,
    shell::{
        ShellError, WindowOptions,
        cli::{self, CliError, Common, Mode},
        run_app,
    },
    test::Harness,
};

use crate::{
    chooser::{ChooseMode, Chooser, chosen_lines},
    film, icons,
    look::Look,
    mock_chaos,
    model::{FileManager, Msg},
    screens,
    show_request::{PROPERTIES_OPTION, SELECT_OPTION, ShowKind, ShowRequest},
    theme_mode::ThemeMode,
};

/// What desktop notifications name as their sender.
const NOTIFICATION_NAME: &str = "mykrut";
/// Matches the name of `data/mykrut.desktop`, which Wayland desktops take the window icon from.
const APP_ID: &str = "mykrut";
/// The window of a picture or a film when no size is given.
const HEADLESS_SIZE: (u32, u32) = (1100, 700);

pub const USAGE: &str = "usage: mykrut [PATH...] [--select | --properties] [--choose file|files|folder|save [--save-name NAME] [--choose-filter GLOBS]]
  PATH...       folders to open, each in a tab, or files to select in their folder (default: home); file:// and server addresses (sftp://, smb://...) and trash:///, recent:///, starred:///, computer:/// work too
  --select      select the paths in their folders instead of opening the folders among them
  --properties  the same, and show their properties
  --choose MODE   pick a file, files, a folder or a name to save under for another program: prints the chosen paths, one per line, and exits with an error when cancelled
  --save-name NAME   the name the save chooser starts with
  --choose-filter GLOBS   the chooser lists only files matching them, e.g. \"*.png; *.jpg\" (folders always)
  --help        this text; --help-dev lists the options for development and tests";

const DEV_USAGE: &str = "options for development and tests:
  --window WxH  the size of the window or picture
  --mock        run on a throwaway in-memory-like sandbox (also MYKRUT_MOCK=1), touching no real data
  --latency MS  mock mode: delay every listing and file operation by about MS milliseconds
  --fail-rate P mock mode: fail the share P (0 to 1) of listings and file operations
  --png FILE    write one screenshot of the folder without opening a window (also --tree FILE, --stats FILE)
  --screen ID   show a named state of the application (implies --mock); an unknown id lists them
  --screen-theme NAME   show that state in the dark, light or system theme
  --screen-look NAME    show it in the style mykrut, mint, neon or high-contrast
  --film SCRIPT make the films of a TOML script (docs/FILMS.md; implies --mock) in tmp/films/<script> or --film-out DIR, with --film-check only try its steps, with --film-frames [--film-at MS,MS...] write pictures
  --stdio, --mcp   control protocol on stdin and stdout without a window; with --gui it drives the window
  --control SOCKET   the same protocol on a Unix socket, driving the window
  --dbus-service   started by the session bus as org.freedesktop.FileManager1: the first request is shown in this window
  F12 in the window shows frame times; --debug-overlay starts with it shown";

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{name} needs a valid value\n{}", USAGE)]
    InvalidValue { name: &'static str },
    #[error("unknown screen {id}, the screens are:\n{catalog}")]
    UnknownScreen { id: String, catalog: String },
    #[error("unknown option {arg}\n{}", USAGE)]
    UnknownOption { arg: String },
    #[error("nothing was chosen")]
    NothingChosen,
    #[error("--explore is not supported yet")]
    ExploreUnsupported,
    #[error(transparent)]
    Film(#[from] FilmError),
    #[error(transparent)]
    Cli(#[from] CliError),
    #[error(transparent)]
    Shell(#[from] ShellError),
    #[error("mock sandbox: {0}")]
    Mock(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, AppError>;

/// The first folder asked for, so the window starts there, else the home folder.
fn start_directory(request: &ShowRequest) -> PathBuf {
    request
        .places()
        .into_iter()
        .next()
        .map(|place| place.folder)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"))
}

struct Options {
    screen: Option<String>,
    screen_theme: Option<ThemeMode>,
    screen_look: Option<Look>,
    choose: Option<ChooseMode>,
    save_name: Option<String>,
    filter: Option<String>,
    show: ShowRequest,
    /// Started by the session bus, for a request that follows.
    service: bool,
}

fn value<T: std::str::FromStr>(name: &'static str, args: &mut impl Iterator<Item = String>) -> Result<T> {
    args.next()
        .and_then(|v| v.parse().ok())
        .ok_or(AppError::InvalidValue { name })
}

fn chooser(options: &Options) -> Result<Option<Chooser>> {
    let Some(mode) = options.choose else {
        return Ok(None);
    };
    let mut chooser = Chooser::new(mode);
    chooser.name = options.save_name.clone().unwrap_or_default();
    if let Some(pattern) = &options.filter
        && !chooser.set_filter(pattern)
    {
        return Err(AppError::InvalidValue {
            name: "--choose-filter",
        });
    }
    Ok(Some(chooser))
}

/// The application without a window, nothing sent to it yet.
fn windowless(app: FileManager, size: Option<(u32, u32)>) -> Harness<FileManager> {
    let (inbox, shared) = (app.inbox.clone(), app.thumbs.shared.clone());
    let (width, height) = size.unwrap_or(HEADLESS_SIZE);
    let theme = app.theme_choice();
    Harness::new(app)
        .theme_choice(theme)
        .size(width, height)
        .listen(&inbox)
        .assets(icons::assets(shared))
}

fn headless(dir: &Path, common: &Common, options: &Options) -> Result<Harness<FileManager>> {
    let mut app = FileManager::new(dir.to_path_buf());
    app.chooser = chooser(options)?;
    let mut harness = windowless(app, common.size);
    harness.send(if options.show.is_empty() {
        Msg::Refresh
    } else {
        Msg::Show(options.show.clone())
    });
    harness.settle();
    if let Some(id) = &options.screen {
        let screen = screens::find(id).ok_or_else(|| AppError::UnknownScreen {
            id: id.clone(),
            catalog: screens::catalog(),
        })?;
        if let Some(look) = options.screen_look {
            harness.send(Msg::SetLook(look));
        }
        if let Some(theme) = options.screen_theme {
            harness.send(Msg::SetThemeMode(theme));
        }
        screen.show(&mut harness, dir);
    }
    Ok(harness)
}

#[expect(clippy::print_stdout, reason = "a command line tool prints its result")]
pub fn run() -> Result<()> {
    let mut common = Common::default();
    let mut options = Options {
        screen: None,
        screen_theme: None,
        screen_look: None,
        choose: None,
        save_name: None,
        filter: None,
        show: ShowRequest::default(),
        service: false,
    };
    let (mut latency, mut fail_rate) = (0_u64, 0.0_f64);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mock" => continue,
            "--screen" => {
                options.screen = Some(value("--screen", &mut args)?);
                continue;
            }
            "--screen-theme" => {
                options.screen_theme = Some(value("--screen-theme", &mut args)?);
                continue;
            }
            "--screen-look" => {
                options.screen_look = Some(value("--screen-look", &mut args)?);
                continue;
            }
            "--choose" => {
                options.choose = Some(value("--choose", &mut args)?);
                continue;
            }
            "--save-name" => {
                options.save_name = Some(value("--save-name", &mut args)?);
                continue;
            }
            "--choose-filter" => {
                options.filter = Some(value("--choose-filter", &mut args)?);
                continue;
            }
            SELECT_OPTION => {
                options.show.kind = ShowKind::Select;
                continue;
            }
            PROPERTIES_OPTION => {
                options.show.kind = ShowKind::Properties;
                continue;
            }
            "--help-dev" => {
                println!("{DEV_USAGE}");
                return Ok(());
            }
            "--dbus-service" => {
                options.service = true;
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
            if !common.take(&arg, &mut args)? {
                return Err(AppError::UnknownOption { arg });
            }
        } else {
            options.show.targets.push(arg);
        }
    }
    if common.help {
        println!("{USAGE}");
        return Ok(());
    }
    mock_chaos::configure(latency, fail_rate);
    let dir = start_directory(&options.show);
    match common.mode()? {
        Mode::Window { control, debug_overlay } => {
            let mut app = FileManager::new(dir);
            app.chooser = chooser(&options)?;
            app.awaits_request = options.service;
            let show = options.show;
            let chosen = app.chooser.as_ref().map(|c| c.chosen.clone());
            let saving = options.choose == Some(ChooseMode::Save);
            let title = match (crate::mock::is_mock(), app.is_root) {
                (true, _) => "mykrut - MOCK MODE (no real data)",
                (false, true) => "mykrut (root)",
                (false, false) => "mykrut",
            };
            let inbox = app.inbox.clone();
            let shared = app.thumbs.shared.clone();
            let window = common.size.unwrap_or((app.saved_window.width, app.saved_window.height));
            let options = WindowOptions {
                title: title.to_owned(),
                maximized: common.size.is_none() && app.saved_window.maximized,
                // a window opened for a folder would cover the one it was opened from
                position: app.saved_window.position.filter(|_| show.is_empty()),
                control,
                debug_overlay,
                own_decorations: true,
                app_name: Some(NOTIFICATION_NAME.to_owned()),
                app_id: Some(APP_ID.to_owned()),
                icon: crate::about::window_icon(),
                ..common.window_options()
            };
            run_app(app, options, |mut harness| {
                harness = harness.size(window.0, window.1).assets(icons::assets(shared));
                harness.runtime_mut().listen(&inbox);
                harness.runtime_mut().send(Msg::ApplyTheme);
                harness.runtime_mut().send(if show.is_empty() {
                    Msg::RestoreSession
                } else {
                    Msg::Show(show)
                });
                harness.runtime_mut().send(Msg::StartShowService);
                harness.runtime_mut().send(Msg::DevicesTick);
                harness.runtime_mut().send(Msg::WindowTick);
                if saving {
                    harness.runtime_mut().send(Msg::ChooserFocus);
                }
                Server::new(harness)
            })?;
            if let Some(chosen) = chosen {
                crate::write_later::flush();
                crate::mock::cleanup();
                let lines = chosen_lines(&chosen).ok_or(AppError::NothingChosen)?;
                println!("{lines}");
                return Ok(());
            }
        }
        Mode::Picture(picture) => {
            let text = cli::picture(headless(&dir, &common, &options)?, &picture)?;
            println!("{text}");
        }
        Mode::Serve(how) => {
            cli::serve(Server::new(headless(&dir, &common, &options)?), how)?;
        }
        Mode::Explore(_) => return Err(AppError::ExploreUnsupported),
        Mode::Film(request) => {
            let size = common.size;
            let build = || {
                let mut harness = windowless(FileManager::new(dir.clone()), size);
                harness.send(Msg::Refresh);
                harness
            };
            println!("{}", film::run(build, &dir, &request)?);
        }
    }
    crate::write_later::flush();
    crate::mock::cleanup();
    Ok(())
}
