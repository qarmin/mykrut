//! Thumbnails made by the programs other packages install for them: the `thumbnailers/*.thumbnailer` files of the XDG
//! data directories, which Nautilus and Nemo use for fonts, e-books, office documents, 3D models and so on.
//!
//! A thumbnailer reads files from anywhere, so one of the system runs inside bubblewrap when that works here (as in
//! GNOME): no network, nothing visible but `/usr`, the file and the folder of the picture.

use std::{
    collections::HashMap,
    ffi::OsString,
    os::unix::{
        fs::DirBuilderExt,
        process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use tracing::debug;

use super::{
    Origin, Result, ThumbSize, ThumbnailError, cache_path_for, file_uri, is_cache_fresh, is_marked_failed, write_fitted,
};
use crate::{
    mime_db::{data_dirs, mime_by_name},
    user_actions::{on_path, section, words_beside},
};

const EXTENSION: &str = "thumbnailer";
const SECTION: &str = "Thumbnailer Entry";
/// A thumbnailer still running after this long is stuck on its file.
const TIME_LIMIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(10);
const SANDBOX: &str = "bwrap";
/// Where the sandbox shows the file and the folder for the picture.
const SANDBOX_IN: &str = "/run/thumbnailer/in";
const SANDBOX_OUT: &str = "/run/thumbnailer/out";
const PICTURE: &str = "thumbnail.png";

static INSTALLED: OnceLock<Thumbnailers> = OnceLock::new();
static SANDBOX_WORKS: OnceLock<bool> = OnceLock::new();

/// Finds the installed thumbnailers, those of the user alone with `user_only`. Until this is called there are none, so
/// tests do not depend on the machine.
pub fn use_thumbnailers(user_only: bool) {
    let mut dirs = data_dirs();
    if user_only {
        dirs.truncate(1);
    }
    INSTALLED.get_or_init(|| Thumbnailers::load(&dirs));
}

/// Whether a program is installed that makes thumbnails of this type.
pub fn has_thumbnailer(mime: &str) -> bool {
    INSTALLED
        .get()
        .is_some_and(|installed| installed.by_mime.contains_key(mime))
}

#[derive(Debug, Default)]
pub(super) struct Thumbnailers {
    /// The words of the `Exec` line by MIME type.
    by_mime: HashMap<String, Vec<String>>,
}

/// What the words of an `Exec` line stand for.
struct Job<'a> {
    source: &'a Path,
    picture: &'a Path,
    pixels: u32,
}

impl Job<'_> {
    fn fill(&self, word: &str) -> OsString {
        let mut out = OsString::new();
        let mut rest = word;
        while let Some((before, after)) = rest.split_once('%') {
            out.push(before);
            let mut chars = after.chars();
            match chars.next() {
                Some('i') => out.push(self.source),
                Some('u') => out.push(file_uri(self.source)),
                Some('o') => out.push(self.picture),
                Some('s') => out.push(self.pixels.to_string()),
                Some('%') | None => out.push("%"),
                Some(other) => out.push(format!("%{other}")),
            }
            rest = chars.as_str();
        }
        out.push(rest);
        out
    }
}

impl Thumbnailers {
    /// A file of an earlier directory hides one of the same name in a later directory.
    pub(super) fn load(data_dirs: &[PathBuf]) -> Self {
        let mut files: HashMap<OsString, PathBuf> = HashMap::new();
        for dir in data_dirs {
            let Ok(listed) = std::fs::read_dir(dir.join("thumbnailers")) else {
                continue;
            };
            for path in listed.flatten().map(|entry| entry.path()) {
                if path.extension().is_some_and(|ext| ext == EXTENSION)
                    && let Some(name) = path.file_name()
                {
                    files.entry(name.to_owned()).or_insert(path);
                }
            }
        }
        let mut files: Vec<_> = files.into_iter().collect();
        files.sort_unstable();
        let mut thumbnailers = Self::default();
        for (_, path) in files {
            if let Ok(text) = std::fs::read_to_string(&path) {
                thumbnailers.add(&text);
            }
        }
        thumbnailers
    }

    fn add(&mut self, text: &str) {
        let Some(keys) = section(text, SECTION) else {
            return;
        };
        if keys.get("TryExec").is_some_and(|program| !on_path(program)) {
            return;
        }
        let (Some(exec), Some(types)) = (keys.get("Exec"), keys.get("MimeType")) else {
            return;
        };
        let words = words_beside(exec, Path::new("/"));
        if !words.first().is_some_and(|program| on_path(program)) {
            return;
        }
        for mime in types.split(';').map(str::trim).filter(|mime| !mime.is_empty()) {
            self.by_mime.entry(mime.to_owned()).or_insert_with(|| words.clone());
        }
    }

    fn words(&self, src: &Path) -> Option<&[String]> {
        let name = src.file_name()?.to_str()?;
        let mime = mime_by_name(name).or_else(|| mime_guess::from_path(src).first_raw())?;
        self.by_mime.get(mime).map(Vec::as_slice)
    }
}

/// The thumbnail an installed program makes of `src`; `None` when there is no such program or it failed on this file
/// before.
pub(super) fn generate(src: &Path, size: ThumbSize, app_name: &str) -> Option<Result<PathBuf>> {
    let words = INSTALLED.get()?.words(src)?;
    (!is_marked_failed(src, app_name)).then(|| make(words, src, size, TIME_LIMIT))
}

pub(super) fn make(words: &[String], src: &Path, size: ThumbSize, limit: Duration) -> Result<PathBuf> {
    let canonical = std::fs::canonicalize(src)?;
    let uri = file_uri(&canonical);
    let target = cache_path_for(&uri, size).ok_or(ThumbnailError::NoCacheDir)?;
    let mtime = std::fs::metadata(&canonical)?.modified()?;
    if is_cache_fresh(&target, mtime) {
        return Ok(target);
    }
    let Some(program) = words.first() else {
        return Err(ThumbnailError::ToolMissing("thumbnailer"));
    };
    let work = WorkDir::new()?;
    let mut command = if of_the_system(program) && sandbox_works() {
        sandboxed(words, &canonical, &work.0, size.pixels())
    } else {
        plain(words, &canonical, &work.0, size.pixels())
    };
    let status = run(&mut command, limit)?;
    let picture = work.0.join(PICTURE);
    if !status.success() || !picture.exists() {
        return Err(ThumbnailError::Thumbnailer {
            program: program.clone(),
            status,
        });
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_fitted(
        &imagia::decode_file(&picture)?,
        size,
        &target,
        Origin { uri: &uri, mtime },
    )?;
    debug!(target = %target.display(), program, "thumbnail of an installed thumbnailer written");
    Ok(target)
}

fn plain(words: &[String], source: &Path, out: &Path, pixels: u32) -> Command {
    let job = Job {
        source,
        picture: &out.join(PICTURE),
        pixels,
    };
    let mut words = words.iter().map(|word| job.fill(word));
    let mut command = Command::new(words.next().unwrap_or_default());
    command.args(words).current_dir(out);
    command
}

/// A sandbox that shows `/usr` and what programs need to start, nothing of the user and no network.
fn sandbox() -> Command {
    let mut command = Command::new(SANDBOX);
    command.args(["--unshare-all", "--die-with-parent", "--new-session"]);
    command.args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--chdir", "/"]);
    command.args(["--ro-bind", "/usr", "/usr"]);
    for dir in ["/bin", "/sbin", "/lib", "/lib64", "/lib32"] {
        match std::fs::read_link(dir) {
            Ok(link) => command.arg("--symlink").arg(link).arg(dir),
            Err(_) => command.args(["--ro-bind-try", dir, dir]),
        };
    }
    for path in [
        "/etc/ld.so.cache",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/etc/alternatives",
        "/etc/fonts",
        "/var/cache/fontconfig",
    ] {
        command.args(["--ro-bind-try", path, path]);
    }
    command.args(["--setenv", "GIO_USE_VFS", "local", "--setenv", "HOME", "/tmp"]);
    command
}

fn sandboxed(words: &[String], source: &Path, out: &Path, pixels: u32) -> Command {
    let mut shown = PathBuf::from(SANDBOX_IN);
    shown.extend(source.file_name());
    let job = Job {
        source: &shown,
        picture: &Path::new(SANDBOX_OUT).join(PICTURE),
        pixels,
    };
    let mut command = sandbox();
    command.arg("--ro-bind").arg(source).arg(&shown);
    command.arg("--bind").arg(out).arg(SANDBOX_OUT);
    command.arg("--").args(words.iter().map(|word| job.fill(word)));
    command
}

/// The sandbox shows only `/usr`, so a program the user installed at home would not start in it.
fn of_the_system(program: &str) -> bool {
    let found = if program.contains('/') {
        Some(PathBuf::from(program))
    } else {
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join(program))
                .find(|file| file.is_file())
        })
    };
    found
        .and_then(|file| std::fs::canonicalize(file).ok())
        .is_some_and(|file| file.starts_with("/usr") && !file.starts_with("/usr/local"))
}

/// Containers and some systems do not let a user make namespaces; there the programs run as they are, like in Nemo.
fn sandbox_works() -> bool {
    *SANDBOX_WORKS.get_or_init(|| {
        let works = run(sandbox().args(["--", "true"]), TIME_LIMIT).is_ok_and(|status| status.success());
        debug!(works, "sandbox for thumbnailers");
        works
    })
}

/// Runs `command` and everything it starts for at most `limit`.
fn run(command: &mut Command, limit: Duration) -> std::io::Result<ExitStatus> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= limit {
            // SAFETY: kill takes plain numbers; the group is that of the child, which was not waited for yet, so its
            // id cannot belong to anything else.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            child.wait()?;
            return Ok(ExitStatus::from_raw(libc::SIGKILL));
        }
        std::thread::sleep(POLL);
    }
}

/// A private folder a thumbnailer writes its picture into, removed at the end.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mykrut-thumbnailer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    /// A data directory with a thumbnailer for `.odt` files whose script has this body.
    fn data_dir(name: &str, body: &str) -> (PathBuf, Thumbnailers) {
        let dir = crate::test_support::scratch_dir(name);
        fs::create_dir_all(dir.join("thumbnailers")).unwrap();
        let program = dir.join("make thumb.sh");
        fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            dir.join("thumbnailers/office.thumbnailer"),
            format!(
                "[Thumbnailer Entry]\nTryExec=sh\nExec=\"{}\" -s %s %u %i %o\nMimeType=application/vnd.oasis.opendocument.text;font/ttf;\n",
                program.display()
            ),
        )
        .unwrap();
        let found = Thumbnailers::load(&[dir.join("missing"), dir.clone()]);
        (dir, found)
    }

    #[test]
    fn an_installed_program_makes_the_thumbnail_with_the_size_uri_and_paths_it_asks_for() {
        let (dir, found) = data_dir(
            "external-thumb",
            "echo \"$2 $3\" > \"$(dirname \"$0\")/seen\"; cp \"$(dirname \"$0\")/page.png\" \"$5\"",
        );
        let page = imagia::Image::from_u8(400, 800, imagia::ColorType::Rgba, vec![200; 400 * 800 * 4]).unwrap();
        fs::write(dir.join("page.png"), page.to_png().unwrap()).unwrap();
        let letter = dir.join("My letter.odt");
        fs::write(&letter, "odt").unwrap();
        let words = found.words(&letter).unwrap();
        let thumb = make(words, &letter, ThumbSize::Large, TIME_LIMIT).unwrap();
        let made = imagia::decode_file(&thumb).unwrap();
        assert_eq!((made.width(), made.height()), (128, 256), "fitted into the asked size");
        let seen = fs::read_to_string(dir.join("seen")).unwrap();
        assert!(
            seen.starts_with("256 file:///") && seen.trim().ends_with("/My%20letter.odt"),
            "{seen}"
        );

        fs::remove_file(dir.join("seen")).unwrap();
        assert_eq!(make(words, &letter, ThumbSize::Large, TIME_LIMIT).unwrap(), thumb);
        assert!(!dir.join("seen").exists(), "the second time comes from the cache");
        assert!(found.words(Path::new("/a/notes.txt")).is_none());
        fs::remove_file(&thumb).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_that_fails_writes_nothing_or_hangs_gives_an_error() {
        let limit = Duration::from_millis(200);
        for (name, body) in [
            ("external-fails", "exit 3"),
            ("external-nothing", "true"),
            ("external-hangs", "sleep 30"),
        ] {
            let (dir, found) = data_dir(name, body);
            let file = dir.join("a.odt");
            fs::write(&file, "odt").unwrap();
            let started = Instant::now();
            let error = make(found.words(&file).unwrap(), &file, ThumbSize::Normal, limit).unwrap_err();
            assert!(matches!(error, ThumbnailError::Thumbnailer { .. }), "{name}: {error}");
            assert!(started.elapsed() < Duration::from_secs(10), "{name}");
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_thumbnailer_whose_program_is_missing_is_not_offered_and_a_file_of_the_user_hides_that_of_the_system() {
        let mut found = Thumbnailers::default();
        found.add("[Thumbnailer Entry]\nTryExec=no-such-program-x\nExec=sh %i %o\nMimeType=a/b;\n");
        found.add("[Thumbnailer Entry]\nExec=no-such-program-x %i %o\nMimeType=a/b;\n");
        found.add("[Thumbnailer Entry]\nMimeType=a/b;\n");
        assert!(found.by_mime.is_empty(), "{found:?}");

        let (user, system) = (
            data_dir("external-user", "true").0,
            data_dir("external-system", "true").0,
        );
        let found = Thumbnailers::load(&[user.clone(), system.clone()]);
        let program = found.words(Path::new("/a/b.odt")).unwrap()[0].clone();
        assert!(Path::new(&program).starts_with(&user), "{program}");
        fs::remove_dir_all(&user).unwrap();
        fs::remove_dir_all(&system).unwrap();
    }

    #[test]
    fn the_sandbox_gets_the_file_read_only_and_only_the_folder_of_the_picture_to_write() {
        let words = [
            "thumb".to_owned(),
            "%i".to_owned(),
            "--out=%o".to_owned(),
            "%s%%".to_owned(),
        ];
        let command = sandboxed(&words, Path::new("/home/me/a b.odt"), Path::new("/tmp/out"), 128);
        let args: Vec<_> = command.get_args().map(|arg| arg.to_str().unwrap()).collect();
        let end = args.iter().position(|arg| *arg == "--").unwrap();
        assert_eq!(
            args[end..],
            [
                "--",
                "thumb",
                "/run/thumbnailer/in/a b.odt",
                "--out=/run/thumbnailer/out/thumbnail.png",
                "128%"
            ]
        );
        assert_eq!(
            args[end - 6..end],
            [
                "--ro-bind",
                "/home/me/a b.odt",
                "/run/thumbnailer/in/a b.odt",
                "--bind",
                "/tmp/out",
                SANDBOX_OUT
            ]
        );
        assert!(of_the_system("sh") && !of_the_system("/home/me/bin/thumb"));
    }
}
