//! Films of the application (`--film`, `docs/FILMS.md`): the scripts of `app/films` carried out by zelazo's film maker,
//! with the actions a user has and zelazo's generic ones lack.
//!
//! The drawn pointer follows only the generic actions, so before every action of our own with a target stands a wheel
//! turn of nothing over it, and a drag is a row of small moves timed like the glide of the pointer.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, de::Error as _};
use zelazo::{
    app::{KeyChord, Modifiers},
    film::{self, Action, FilmError, FilmRequest, FilmTask, Generic, Production, Step},
    test::Harness,
};

use crate::{
    model::{FileManager, Msg},
    screens,
    theme_mode::ThemeMode,
};

const AT: &str = "at_ms";
/// Our own shorter way to say when: so long after the step above, which moves with it when one is added before.
const AFTER: &str = "after_ms";
const STEP: &str = "step";

/// The pointer is over its target so long before it presses, for the hover color to show.
const HOVER_BEFORE_MS: u64 = 120;
/// How long the drawn pointer takes to glide to the next target (`MOVE_MS` of zelazo-film).
const GLIDE_MS: u64 = 300;
const FRAME_MS: u64 = 16;
/// A turn of the wheel is spread over so many frames.
const WHEEL_PARTS: u64 = 18;
const LETTER_MS: u64 = 70;

/// What a `[[step]]` can do besides the generic `caption`, `press`, `type` and `scroll`.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum FilmAction {
    /// The folder at `path` below the home folder, `""` for the home folder itself.
    Open {
        path: String,
    },
    /// A named state of the application (`mykrut --screen`).
    Screen {
        id: String,
    },
    Theme {
        theme: ThemeMode,
    },
    /// A key with the ones held, `"Ctrl+Shift+N"`, for whatever has the focus.
    Key {
        #[serde(deserialize_with = "chord")]
        chord: KeyChord,
    },
    /// A click of the right button.
    Menu {
        target: String,
    },
    /// A double click.
    Double {
        target: String,
    },
    /// A click with keys held.
    Pick {
        target: String,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
    },
    Hover {
        target: String,
    },
    /// Pulls the middle of `from` to the middle of `to` and lets go.
    Drag {
        from: String,
        to: String,
    },
    #[serde(skip)]
    Internal(Internal),
}

/// What the actions above and the generic ones are taken apart into.
#[derive(Clone, Debug)]
pub enum Internal {
    /// The pointer over `target`, when it is there already.
    Near {
        target: String,
    },
    Grab {
        target: String,
    },
    /// The pressed pointer at `share` of the way between two nodes.
    Pull {
        from: String,
        to: String,
        share: f32,
    },
    Release {
        target: String,
    },
    /// What was started has its answer: folders are read, pictures are ready, copies ended or ask, nothing in the window is wrong.
    Settle,
}

/// How a `[[variant]]` starts.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub theme: Option<ThemeMode>,
    pub screen: Option<String>,
}

fn chord<'de, D: Deserializer<'de>>(text: D) -> Result<KeyChord, D::Error> {
    String::deserialize(text)?.parse().map_err(D::Error::custom)
}

type Ui = Harness<FileManager>;
type Script = film::Script<Look, FilmAction>;

struct Films<F> {
    /// The window on the home folder; the mock sandbox under it is shared by the variants of a script.
    build: F,
    home: PathBuf,
}

/// Carries out what `--film` asks; the result says what was written.
pub fn run(build: impl Fn() -> Ui + Sync, home: &Path, request: &FilmRequest) -> Result<String, FilmError> {
    let path = request.script().map_err(FilmError::Script)?;
    let text = std::fs::read_to_string(path).map_err(|error| FilmError::Read(path.to_owned(), error))?;
    let mut script = Script::parse(&absolute(&text)?)?;
    let origins = expand(&mut script.steps)?;
    crate::film_home::dress(home)?;
    let films = Films {
        build,
        home: home.to_owned(),
    };
    let out = request.out_dir(path);
    let written = match &request.task {
        FilmTask::Check => return film::check(&films, &script).map_err(|error| at_origin(error, &origins)),
        FilmTask::Render => film::render(&films, &script, &out),
        FilmTask::Frames { at } => film::frames(&films, &script, &out, at),
    }
    .map_err(|error| at_origin(error, &origins))?;
    let lines: Vec<String> = written.iter().map(|path| format!("wrote {}", path.display())).collect();
    Ok(lines.join("\n"))
}

/// The script with every `after_ms` made the `at_ms` the film maker reads.
fn absolute(text: &str) -> Result<String, FilmError> {
    let mut script: toml::Table = toml::from_str(text).map_err(|error| FilmError::Script(error.to_string()))?;
    let mut now = 0;
    for (index, step) in script
        .get_mut(STEP)
        .and_then(toml::Value::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(step) = step.as_table_mut() else { continue };
        let after = step.remove(AFTER).and_then(|value| value.as_integer());
        let at = step.get(AT).and_then(toml::Value::as_integer);
        now = match (after, at) {
            (Some(after), None) => now + after,
            (None, Some(at)) => at,
            _ => {
                return Err(FilmError::Step {
                    index,
                    message: format!("a step needs either {AT} or {AFTER}, a whole number of milliseconds"),
                });
            }
        };
        step.insert(AT.to_owned(), toml::Value::Integer(now));
    }
    toml::to_string(&script).map_err(|error| FilmError::Script(error.to_string()))
}

fn pointer_to(target: &str) -> Action<FilmAction> {
    Action::Generic(Generic::Scroll {
        target: target.to_owned(),
        dx: 0.0,
        dy: 0.0,
    })
}

const fn internal(action: Internal) -> Action<FilmAction> {
    Action::App(FilmAction::Internal(action))
}

/// The curve the drawn pointer glides along.
fn eased(progress: f32) -> f32 {
    progress * progress * 2.0f32.mul_add(-progress, 3.0)
}

/// The steps one step of a script is taken apart into, with their distance from its moment.
fn parts(action: Action<FilmAction>) -> Vec<(u64, Action<FilmAction>)> {
    match action {
        Action::Generic(Generic::Caption { .. }) => vec![(0, action)],
        Action::Generic(Generic::Press { .. }) => vec![(0, action), (0, internal(Internal::Settle))],
        Action::Generic(Generic::Type { target, text }) => (0..)
            .zip(text.chars())
            .map(|(number, letter)| {
                let typed = Generic::Type {
                    target: target.clone(),
                    text: letter.to_string(),
                };
                (number * LETTER_MS, Action::Generic(typed))
            })
            .chain([(text.chars().count() as u64 * LETTER_MS, internal(Internal::Settle))])
            .collect(),
        Action::Generic(Generic::Scroll { target, dx, dy }) => (0..WHEEL_PARTS)
            .map(|part| {
                let turned = Generic::Scroll {
                    target: target.clone(),
                    dx: dx / WHEEL_PARTS as f32,
                    dy: dy / WHEEL_PARTS as f32,
                };
                (part * FRAME_MS, Action::Generic(turned))
            })
            .chain([(WHEEL_PARTS * FRAME_MS, internal(Internal::Settle))])
            .collect(),
        Action::App(FilmAction::Drag { from, to }) => {
            let pulled = (1..=GLIDE_MS / FRAME_MS).map(|part| {
                let pull = Internal::Pull {
                    from: from.clone(),
                    to: to.clone(),
                    share: eased((part * FRAME_MS) as f32 / GLIDE_MS as f32),
                };
                (part * FRAME_MS, internal(pull))
            });
            [
                (0, pointer_to(&from)),
                (0, internal(Internal::Grab { target: from.clone() })),
            ]
            .into_iter()
            .chain(pulled)
            .chain([
                (GLIDE_MS, pointer_to(&to)),
                (
                    GLIDE_MS,
                    internal(Internal::Pull {
                        from: from.clone(),
                        to: to.clone(),
                        share: 1.0,
                    }),
                ),
                (2 * GLIDE_MS, internal(Internal::Release { target: to.clone() })),
                (2 * GLIDE_MS, internal(Internal::Settle)),
            ])
            .collect()
        }
        Action::App(own) => {
            let target = target(&own).map(pointer_to);
            target
                .into_iter()
                .chain([Action::App(own), internal(Internal::Settle)])
                .map(|action| (0, action))
                .collect()
        }
    }
}

fn target(action: &FilmAction) -> Option<&str> {
    match action {
        FilmAction::Menu { target }
        | FilmAction::Double { target }
        | FilmAction::Pick { target, .. }
        | FilmAction::Hover { target } => Some(target),
        FilmAction::Drag { .. }
        | FilmAction::Open { .. }
        | FilmAction::Screen { .. }
        | FilmAction::Theme { .. }
        | FilmAction::Key { .. }
        | FilmAction::Internal(_) => None,
    }
}

fn aimed_at(action: &Action<FilmAction>) -> Option<&str> {
    match action {
        Action::Generic(Generic::Press { target } | Generic::Type { target, .. } | Generic::Scroll { target, .. }) => {
            Some(target)
        }
        Action::Generic(Generic::Caption { .. }) => None,
        Action::App(FilmAction::Drag { from, .. }) => Some(from),
        Action::App(own) => target(own),
    }
}

/// Takes the steps apart; the result says for each new step which one of the script it came from.
fn expand(steps: &mut Vec<Step<FilmAction>>) -> Result<Vec<usize>, FilmError> {
    let mut expanded: Vec<Step<FilmAction>> = Vec::new();
    let mut origins = Vec::new();
    for (index, step) in std::mem::take(steps).into_iter().enumerate() {
        let busy_until = expanded.last().map_or(0, |last| last.at_ms);
        if step.at_ms < busy_until {
            return Err(FilmError::Step {
                index,
                message: format!(
                    "the step above it lasts until {busy_until} ms, this one is at {} ms",
                    step.at_ms
                ),
            });
        }
        let mut put = |at_ms, action| {
            expanded.push(Step { at_ms, action });
            origins.push(index);
        };
        if let Some(target) = aimed_at(&step.action) {
            let near = Internal::Near {
                target: target.to_owned(),
            };
            put(
                step.at_ms.saturating_sub(HOVER_BEFORE_MS).max(busy_until),
                internal(near),
            );
        }
        for (after, action) in parts(step.action) {
            put(step.at_ms + after, action);
        }
    }
    *steps = expanded;
    Ok(origins)
}

/// `error` naming the step of the script instead of the part of it that failed.
fn at_origin(error: FilmError, origins: &[usize]) -> FilmError {
    match error {
        FilmError::Step { index, message } => FilmError::Step {
            index: origins.get(index).copied().unwrap_or(index),
            message,
        },
        other => other,
    }
}

impl<F: Fn() -> Ui + Sync> Production for Films<F> {
    type App = FileManager;
    type Variant = Look;
    type Action = FilmAction;
    type Stage = ();

    fn harness(&self, look: Option<&Look>) -> Result<(Ui, ()), String> {
        let mut h = (self.build)();
        h.send(Msg::DevicesListed(crate::mock::devices()));
        let look = look.unwrap_or(&Look {
            theme: None,
            screen: None,
        });
        if let Some(theme) = look.theme {
            h.send(Msg::SetThemeMode(theme));
        }
        if let Some(id) = &look.screen {
            show(&mut h, id, &self.home)?;
        }
        Ok((h, ()))
    }

    fn act(&self, h: &mut Ui, (): &mut (), action: &FilmAction) -> Result<(), String> {
        let done = match action {
            FilmAction::Open { path } => {
                screens::go(h, &self.home.join(path));
                Ok(())
            }
            FilmAction::Screen { id } => return show(h, id, &self.home),
            FilmAction::Theme { theme } => {
                h.send(Msg::SetThemeMode(*theme));
                Ok(())
            }
            FilmAction::Key { chord } => h.press_key(chord.key, chord.modifiers).map(drop),
            FilmAction::Menu { target } => h.context_click(target.as_str()).map(drop),
            FilmAction::Double { target } => h.double_click(target.as_str()).map(drop),
            FilmAction::Pick { target, ctrl, shift } => {
                let held = Modifiers {
                    ctrl: *ctrl,
                    shift: *shift,
                    ..Modifiers::NONE
                };
                h.click_with(target.as_str(), held).map(drop)
            }
            FilmAction::Hover { target } => h.hover(target.as_str()),
            FilmAction::Drag { .. } => return Err("a drag is taken apart before it runs".to_owned()),
            FilmAction::Internal(internal) => return part(h, internal),
        };
        done.map_err(|error| error.to_string())
    }
}

fn show(h: &mut Ui, id: &str, home: &Path) -> Result<(), String> {
    let screen = screens::find(id).ok_or_else(|| format!("unknown screen {id}, see mykrut --screen"))?;
    screen.show(h, home);
    Ok(())
}

fn middle(h: &mut Ui, target: &str) -> Result<(f32, f32), String> {
    let rect = h.rect(target).map_err(|error| error.to_string())?;
    Ok((rect.x + rect.width / 2.0, rect.y + rect.height / 2.0))
}

fn part(h: &mut Ui, internal: &Internal) -> Result<(), String> {
    match internal {
        Internal::Near { target } => {
            if h.rect(target.as_str()).is_ok() {
                h.hover(target.as_str()).map_err(|error| error.to_string())?;
            }
        }
        Internal::Grab { target } => {
            let at = middle(h, target)?;
            h.press_down(at).map_err(|error| error.to_string())?;
        }
        Internal::Pull { from, to, share } => {
            let (from, to) = (middle(h, from)?, middle(h, to)?);
            let at = |from: f32, to: f32| (to - from).mul_add(*share, from);
            h.drag_to(at(from.0, to.0), at(from.1, to.1))
                .map_err(|error| error.to_string())?;
        }
        Internal::Release { target } => {
            let at = middle(h, target)?;
            h.release(at).map_err(|error| error.to_string())?;
        }
        Internal::Settle => {
            h.settle();
            h.wait_until(screens::WAIT, |app| {
                app.tabs.iter().all(|tab| !tab.loading)
                    && app.thumbs.in_flight() == 0
                    && app.counts_pending() == 0
                    && app.transfers.iter().all(|t| t.conflict.is_some() || t.paused)
            });
            h.settle();
            let wrong = h.diagnostics().map_err(|error| error.to_string())?;
            if !wrong.is_empty() {
                return Err(format!("the window is wrong after it: {wrong:?}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str) -> Vec<Step<FilmAction>> {
        let head = "format = 1\n[[film]]\nfile = \"a.mp4\"\n";
        Script::parse(&absolute(&format!("{head}{text}")).unwrap())
            .unwrap()
            .steps
    }

    #[test]
    fn after_ms_counts_from_the_step_above() {
        let steps = steps(
            "[[step]]\nat_ms = 500\naction = \"open\"\npath = \"\"\n[[step]]\nafter_ms = 250\naction = \"theme\"\ntheme = \"light\"\n",
        );
        assert_eq!(steps.iter().map(|step| step.at_ms).collect::<Vec<_>>(), [500, 750]);
        let both = "format = 1\n[[step]]\nat_ms = 1\nafter_ms = 1\naction = \"open\"\npath = \"\"\n";
        assert!(matches!(absolute(both), Err(FilmError::Step { index: 0, .. })));
    }

    #[test]
    fn a_step_inside_a_drag_is_refused_and_named() {
        let mut steps = steps(
            "[[step]]\nat_ms = 0\naction = \"drag\"\nfrom = \"a\"\nto = \"b\"\n[[step]]\nafter_ms = 100\naction = \"press\"\ntarget = \"c\"\n",
        );
        let error = expand(&mut steps).unwrap_err();
        assert!(matches!(error, FilmError::Step { index: 1, .. }), "{error}");
    }

    #[test]
    fn parts_stay_in_time_order_and_know_their_step() {
        let mut steps = steps(
            "[[step]]\nat_ms = 0\naction = \"type\"\ntarget = \"a\"\ntext = \"abc\"\n[[step]]\nafter_ms = 250\naction = \"menu\"\ntarget = \"b\"\n",
        );
        let origins = expand(&mut steps).unwrap();
        assert!(steps.is_sorted_by_key(|step| step.at_ms));
        assert_eq!(origins.len(), steps.len());
        let error = FilmError::Step {
            index: steps.len() - 1,
            message: String::new(),
        };
        assert!(matches!(at_origin(error, &origins), FilmError::Step { index: 1, .. }));
    }
}
