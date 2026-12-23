//! The `Exec` line of an action: its tokens filled in and split into arguments the way Nemo does, without a shell.

use std::path::{Path, PathBuf};

use super::{Quote, file_name};
use crate::scripts::file_uri;

/// Programs whose `-c` argument is a script, in which a file name must not act as code.
const SHELLS: [&str; 6] = ["sh", "bash", "dash", "zsh", "ksh", "fish"];

/// What the tokens stand for.
pub(super) struct Tokens<'a> {
    pub selected: Vec<&'a Path>,
    pub current: &'a Path,
}

enum Value {
    One(String),
    Each(Vec<String>),
}

impl Tokens<'_> {
    /// `None` for a character that is no token.
    fn value(&self, token: char) -> Option<Value> {
        let first = self.selected.first();
        Some(match token {
            'F' => Value::Each(self.selected.iter().map(|p| p.display().to_string()).collect()),
            'U' => Value::Each(self.selected.iter().map(|p| file_uri(p)).collect()),
            'P' => Value::One(self.current.display().to_string()),
            'p' => Value::One(file_name(self.current)),
            'f' | 'N' => Value::One(first.map_or_default(|p| file_name(p))),
            'e' => Value::One(
                first
                    .and_then(|p| p.file_stem())
                    .map_or_default(|stem| stem.to_string_lossy().into_owned()),
            ),
            'D' => Value::One(
                first
                    .and_then(|p| crate::mounts::device_of(p))
                    .map_or_default(|device| device.display().to_string()),
            ),
            // the X11 id of the window: there is none under Wayland, and nothing here to tell it
            'X' => Value::One(String::new()),
            '%' => Value::One('%'.to_string()),
            _ => return None,
        })
    }

    /// The tokens in a label.
    pub fn fill(&self, text: &str) -> String {
        let mut out = String::new();
        for part in parts(text) {
            match part {
                Part::Char(c) => out.push(c),
                Part::Token(token) => match self.value(token) {
                    Some(Value::One(value)) => out.push_str(&value),
                    Some(Value::Each(values)) => out.push_str(&values.join(" ")),
                    None => out.extend(['%', token]),
                },
            }
        }
        out
    }
}

enum Part {
    Char(char),
    Token(char),
}

fn parts(text: &str) -> impl Iterator<Item = Part> {
    let mut chars = text.chars();
    std::iter::from_fn(move || {
        let c = chars.next()?;
        Some(match c {
            '%' => chars.next().map_or(Part::Char('%'), Part::Token),
            c => Part::Char(c),
        })
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellQuote {
    None,
    Single,
    Double,
}

/// Which quotes are open at the end of a piece of shell script.
fn open_quote(script: &str) -> ShellQuote {
    let mut state = ShellQuote::None;
    let mut chars = script.chars();
    while let Some(c) = chars.next() {
        state = match (state, c) {
            (ShellQuote::None, '\'') => ShellQuote::Single,
            (ShellQuote::None, '"') => ShellQuote::Double,
            (ShellQuote::Single, '\'') | (ShellQuote::Double, '"') => ShellQuote::None,
            (ShellQuote::None | ShellQuote::Double, '\\') => {
                chars.next();
                state
            }
            _ => state,
        };
    }
    state
}

/// `text` as plain data at a place of a shell script inside `quote`.
fn shell_data(text: &str, quote: ShellQuote) -> String {
    match quote {
        ShellQuote::None => format!("'{}'", text.replace('\'', r"'\''")),
        ShellQuote::Single => text.replace('\'', r"'\''"),
        ShellQuote::Double => text.chars().fold(String::new(), |mut out, c| {
            if matches!(c, '"' | '\\' | '$' | '`') {
                out.push('\\');
            }
            out.push(c);
            out
        }),
    }
}

fn is_shell(program: &str) -> bool {
    SHELLS.contains(&program.rsplit('/').next().unwrap_or(program))
}

/// Arguments put together piece by piece.
#[derive(Default)]
struct Args {
    done: Vec<String>,
    word: String,
    started: bool,
}

impl Args {
    fn push(&mut self, text: &str) {
        self.word.push_str(text);
        self.started = true;
    }

    fn end_word(&mut self) {
        if std::mem::take(&mut self.started) {
            self.done.push(std::mem::take(&mut self.word));
        }
    }

    /// The word being written is the script of a shell: `sh -c SCRIPT`.
    fn in_script(&self) -> bool {
        self.done.first().is_some_and(|program| is_shell(program))
            && self
                .done
                .last()
                .is_some_and(|flag| flag.starts_with('-') && !flag.starts_with("--") && flag.ends_with('c'))
    }
}

/// `line` as arguments: words end at spaces outside quotes, and the quotes go. A list token outside quotes gives an
/// argument per item when the items are separated by spaces; inside quotes it is one text, each item in the quotes of
/// the action's `Quote`. In the script of a shell every value is escaped for the place it stands at.
pub(super) fn arguments(line: &str, tokens: &Tokens, quote: Quote, separator: &str) -> Vec<String> {
    let mut args = Args::default();
    let mut open: Option<char> = None;
    let mut escaped = false;
    for part in parts(line) {
        let token = match part {
            Part::Char(c) => {
                match (open, c) {
                    _ if std::mem::take(&mut escaped) => {
                        // in double quotes a backslash is only special before these, as in a shell
                        if open.is_some() && !matches!(c, '"' | '\\' | '$' | '`') {
                            args.push("\\");
                        }
                        args.push(c.encode_utf8(&mut [0; 4]));
                    }
                    (None | Some('"'), '\\') => escaped = true,
                    (Some(q), c) if c == q => open = None,
                    (None, '\'' | '"') => {
                        open = Some(c);
                        args.started = true;
                    }
                    (None, c) if c.is_whitespace() => args.end_word(),
                    (_, c) => args.push(c.encode_utf8(&mut [0; 4])),
                }
                continue;
            }
            Part::Token(token) => token,
        };
        if std::mem::take(&mut escaped) {
            args.push("\\");
        }
        let script = args.in_script().then(|| open_quote(&args.word));
        match (tokens.value(token), script) {
            (None, _) => args.push(&format!("%{token}")),
            (Some(Value::One(value)), Some(at)) if token != '%' => args.push(&shell_data(&value, at)),
            (Some(Value::One(value)), _) => args.push(&value),
            (Some(Value::Each(values)), Some(at)) => {
                let values: Vec<String> = values.iter().map(|value| shell_data(value, at)).collect();
                args.push(&values.join(separator));
            }
            (Some(Value::Each(values)), None) if open.is_some() => {
                let values: Vec<String> = values.iter().map(|value| quote.wrap(value)).collect();
                args.push(&values.join(separator));
            }
            (Some(Value::Each(values)), None) if separator.trim().is_empty() => {
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        args.end_word();
                    }
                    args.push(value);
                }
            }
            (Some(Value::Each(values)), None) => args.push(&values.join(separator)),
        }
    }
    args.end_word();
    args.done
}

/// `<script.sh -r %F>` runs `script.sh` beside the action file: the line without the brackets, and that program.
pub(super) fn program_beside(line: &str, beside: &Path) -> (String, Option<PathBuf>) {
    let Some((inside, after)) = line.trim().strip_prefix('<').and_then(|rest| rest.split_once('>')) else {
        return (line.to_owned(), None);
    };
    let inside = inside.trim();
    let (program, rest) = inside.split_once(char::is_whitespace).unwrap_or((inside, ""));
    (format!("{rest} {after}"), Some(beside.join(program)))
}

/// A command line without tokens, as `Conditions` has it.
pub(super) fn words_beside(line: &str, beside: &Path) -> Vec<String> {
    let (line, program) = program_beside(line, beside);
    let tokens = Tokens {
        selected: Vec::new(),
        current: beside,
    };
    let words = arguments(&line.replace('%', "%%"), &tokens, Quote::None, " ");
    program
        .map(|program| program.display().to_string())
        .into_iter()
        .chain(words)
        .collect()
}
