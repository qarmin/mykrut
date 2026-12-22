//! User scripts: executables in a folder, offered in the item menu and run on the selection. They get the same
//! arguments and environment as Nautilus and Nemo scripts, so scripts written for those work unchanged.

use std::{
    fmt::Write as _,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const ANY_EXECUTE_BIT: u32 = 0o111;

/// Environment variables with the selection as newline-terminated paths, by the file managers that read them.
const SELECTED_PATHS_VARS: [&str; 2] = ["NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", "NEMO_SCRIPT_SELECTED_FILE_PATHS"];
const SELECTED_URIS_VARS: [&str; 2] = ["NAUTILUS_SCRIPT_SELECTED_URIS", "NEMO_SCRIPT_SELECTED_URIS"];
const CURRENT_URI_VARS: [&str; 2] = ["NAUTILUS_SCRIPT_CURRENT_URI", "NEMO_SCRIPT_CURRENT_URI"];

/// The visible executable files of `dir` (symlinks followed), sorted by name, at most `limit` of them.
pub fn list(dir: &Path, limit: usize) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut scripts: Vec<PathBuf> = read
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .filter(|path| {
            std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & ANY_EXECUTE_BIT != 0)
        })
        .collect();
    scripts.sort();
    scripts.truncate(limit);
    scripts
}

/// The name a script is shown with: its file name without the extension.
pub fn label(script: &Path) -> String {
    script
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// The command that runs `script` in `current` on `selected`: the paths as arguments and in the Nautilus and Nemo
/// variables, with no terminal attached.
pub fn command(script: &Path, selected: &[PathBuf], current: &Path) -> Command {
    let mut paths = String::new();
    let mut uris = String::new();
    for path in selected {
        let _ = writeln!(paths, "{}", path.display());
        let _ = writeln!(uris, "{}", file_uri(path));
    }
    let mut command = Command::new(script);
    command
        .args(selected)
        .current_dir(current)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for var in SELECTED_PATHS_VARS {
        command.env(var, &paths);
    }
    for var in SELECTED_URIS_VARS {
        command.env(var, &uris);
    }
    for var in CURRENT_URI_VARS {
        command.env(var, file_uri(current));
    }
    command
}

/// A `file://` URI with every byte outside the unreserved set and `/` percent-encoded.
pub(crate) fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_script(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn lists_visible_executables_only_sorted_and_limited() {
        let dir = crate::test_support::scratch_dir("scripts-list");
        write_script(&dir, "resize.sh", "", 0o755);
        write_script(&dir, "Archive", "", 0o700);
        write_script(&dir, "notes.txt", "", 0o644);
        write_script(&dir, ".hidden", "", 0o755);
        std::fs::create_dir(dir.join("folder")).unwrap();
        let names: Vec<String> = list(&dir, 10).iter().map(|p| label(p)).collect();
        assert_eq!(names, ["Archive", "resize"]);
        assert_eq!(list(&dir, 1).len(), 1);
        assert!(list(&dir.join("missing"), 10).is_empty());
    }

    #[test]
    fn a_script_gets_the_selection_as_arguments_and_variables() {
        let dir = crate::test_support::scratch_dir("scripts-run");
        let out = dir.join("out.txt");
        let script = write_script(
            &dir,
            "dump",
            &format!(
                "#!/bin/sh\nprintf '%s|' \"$@\" \"$(pwd)\" \"$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS\" \
                 \"$NEMO_SCRIPT_SELECTED_URIS\" \"$NAUTILUS_SCRIPT_CURRENT_URI\" > '{}'\n",
                out.display()
            ),
            0o755,
        );
        let selected = vec![dir.join("a b.txt"), dir.join("ż.png")];
        let status = command(&script, &selected, &dir).status().unwrap();
        assert!(status.success());
        let got = std::fs::read_to_string(&out).unwrap();
        let d = dir.display();
        let uri = file_uri(&dir);
        assert_eq!(
            got,
            format!("{d}/a b.txt|{d}/ż.png|{d}|{d}/a b.txt\n{d}/ż.png\n|{uri}/a%20b.txt\n{uri}/%C5%BC.png\n|{uri}|")
        );
    }
}
