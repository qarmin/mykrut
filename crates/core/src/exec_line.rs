//! The `Exec` line of an application and a command typed by the user: split into arguments at spaces outside quotes,
//! with the field codes of the desktop entry specification filled in, without a shell.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::uri::file_uri;

/// The keys of a desktop entry that its own `Exec` line may name.
#[derive(Clone, Copy, Debug, Default)]
pub struct Owner<'a> {
    pub name: &'a str,
    pub icon: Option<&'a str>,
    pub file: Option<&'a Path>,
}

/// How the line takes files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    /// It names none: they are appended.
    Nothing,
    One,
    Many,
}

const DEPRECATED_CODES: [char; 6] = ['d', 'D', 'n', 'N', 'v', 'm'];

/// The commands that open `paths` with `line`, program first: one for all, or one for each file when the program takes
/// a single file.
pub fn commands(line: &str, owner: Owner, paths: &[PathBuf]) -> Vec<Vec<OsString>> {
    let takes = takes(line);
    let commands: Vec<Vec<OsString>> = if takes == Takes::Many || paths.is_empty() {
        vec![arguments(line, owner, paths)]
    } else {
        let each = paths.iter().map(|path| {
            let mut args = arguments(line, owner, std::slice::from_ref(path));
            if takes == Takes::Nothing && !args.is_empty() {
                args.push(path.into());
            }
            args
        });
        each.collect()
    };
    commands.into_iter().filter(|args| !args.is_empty()).collect()
}

/// Whether the line says where the files go.
pub fn names_files(line: &str) -> bool {
    takes(line) != Takes::Nothing
}

/// The program of the line.
pub fn program(line: &str) -> Option<OsString> {
    arguments(line, Owner::default(), &[]).into_iter().next()
}

/// The value of a key of a desktop entry without the escapes of the file format.
pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') | None => out.push('\\'),
            Some(other) => out.extend(['\\', other]),
        }
    }
    out
}

fn takes(line: &str) -> Takes {
    let mut takes = Takes::Nothing;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        match chars.next() {
            Some('F' | 'U') => return Takes::Many,
            Some('f' | 'u') => takes = Takes::One,
            _ => {}
        }
    }
    takes
}

#[derive(Default)]
struct Args {
    done: Vec<OsString>,
    word: OsString,
    started: bool,
}

impl Args {
    fn push(&mut self, text: impl AsRef<std::ffi::OsStr>) {
        self.word.push(text);
        self.started = true;
    }

    fn push_char(&mut self, c: char) {
        self.push(&*c.encode_utf8(&mut [0; 4]));
    }

    fn end_word(&mut self) {
        if std::mem::take(&mut self.started) {
            self.done.push(std::mem::take(&mut self.word));
        }
    }

    fn push_each(&mut self, values: impl Iterator<Item = OsString>) {
        for (i, value) in values.enumerate() {
            if i > 0 {
                self.end_word();
            }
            self.push(value);
        }
    }
}

fn arguments(line: &str, owner: Owner, paths: &[PathBuf]) -> Vec<OsString> {
    let mut args = Args::default();
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None | Some('"'), '\\') => {
                let Some(next) = chars.next() else {
                    args.push_char('\\');
                    break;
                };
                if quote.is_some() && !matches!(next, '"' | '\\' | '$' | '`') {
                    args.push_char('\\');
                }
                args.push_char(next);
            }
            (Some(open), c) if c == open => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                args.started = true;
            }
            (None, c) if c.is_whitespace() => args.end_word(),
            (_, '%') => match chars.next() {
                Some('f') => args.push_each(paths.iter().take(1).map(Into::into)),
                Some('F') => args.push_each(paths.iter().map(Into::into)),
                Some('u') => args.push_each(paths.iter().take(1).map(|p| file_uri(p).into())),
                Some('U') => args.push_each(paths.iter().map(|p| file_uri(p).into())),
                Some('i') => {
                    if let Some(icon) = owner.icon {
                        args.push_each(["--icon".into(), icon.into()].into_iter());
                    }
                }
                Some('c') => args.push(owner.name),
                Some('k') => args.push_each(owner.file.into_iter().map(Into::into)),
                Some(code) if DEPRECATED_CODES.contains(&code) => {}
                Some('%') | None => args.push_char('%'),
                Some(other) => {
                    args.push_char('%');
                    args.push_char(other);
                }
            },
            (_, c) => args.push_char(c),
        }
    }
    args.end_word();
    args.done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(line: &str, paths: &[&str]) -> Vec<Vec<String>> {
        let owner = Owner {
            name: "My App",
            icon: Some("my-icon"),
            file: Some(Path::new("/apps/my.desktop")),
        };
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let commands = commands(line, owner, &paths);
        let text = |args: Vec<OsString>| args.into_iter().map(|a| a.into_string().unwrap()).collect();
        commands.into_iter().map(text).collect()
    }

    #[test]
    fn quotes_keep_a_word_together_and_codes_work_inside_a_word() {
        assert_eq!(
            run(r#""/opt/my app/run" --file=%f 'a b' c\ d"#, &["/x y"]),
            [["/opt/my app/run", "--file=/x y", "a b", "c d"]]
        );
        assert_eq!(run(r#"sh "a \"b\" \$c \d""#, &[]), [["sh", r#"a "b" $c \d"#]]);
        assert_eq!(run("printf 100%% %x %F", &["/a"]), [["printf", "100%", "%x", "/a"]]);
        assert_eq!(run("", &["/a"]), [[""; 0]; 0]);
    }

    #[test]
    fn a_program_of_one_file_is_started_for_each_and_one_of_many_once() {
        assert_eq!(run("eog %f", &["/a", "/b"]), [["eog", "/a"], ["eog", "/b"]]);
        assert_eq!(run("eog -n", &["/a", "/b"]), [["eog", "-n", "/a"], ["eog", "-n", "/b"]]);
        assert_eq!(run("vim %F", &["/a", "/b c"]), [["vim", "/a", "/b c"]]);
        assert_eq!(run("vim %U", &["/b c"]), [["vim", "file:///b%20c"]]);
        assert_eq!(run("vim %U", &[]), [["vim"]]);
    }

    #[test]
    fn the_keys_of_the_application_are_filled_in_and_old_codes_dropped() {
        assert_eq!(
            run("app %i -caption %c %k %m", &[]),
            [["app", "--icon", "my-icon", "-caption", "My App", "/apps/my.desktop"]]
        );
        assert_eq!(commands("app %i", Owner::default(), &[]), [["app"]]);
    }

    #[test]
    fn a_name_that_is_not_utf8_stays_as_it_is() {
        use std::os::unix::ffi::OsStrExt;
        let odd = PathBuf::from(std::ffi::OsStr::from_bytes(b"/a\xff"));
        let commands = commands("vim %f", Owner::default(), std::slice::from_ref(&odd));
        assert_eq!(commands, [[OsString::from("vim"), odd.into_os_string()]]);
    }

    #[test]
    fn the_escapes_of_the_file_format_come_off_before_the_quotes() {
        assert_eq!(unescape(r#"sh -c "a\\\\b" x\sy \q"#), r#"sh -c "a\\b" x y \q"#);
    }
}
