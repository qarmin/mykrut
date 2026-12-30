//! Which programs keep a disk busy, read from `/proc`: their working folder, their own file and their open files.

use std::{collections::BTreeSet, fs, path::Path};

const PROC: &str = "/proc";
const FOLDER_LINKS: [&str; 3] = ["cwd", "root", "exe"];

/// Names of the running programs that hold something below `mount`, sorted; those of other users cannot be seen.
pub fn using(mount: &Path) -> Vec<String> {
    let Ok(processes) = fs::read_dir(PROC) else {
        return Vec::new();
    };
    let names: BTreeSet<String> = processes
        .flatten()
        .map(|entry| entry.path())
        .filter(|process| {
            process
                .file_name()
                .is_some_and(|n| n.to_string_lossy().parse::<u32>().is_ok())
        })
        .filter(|process| holds(process, mount))
        .filter_map(|process| fs::read_to_string(process.join("comm")).ok())
        .map(|name| name.trim().to_owned())
        .collect();
    names.into_iter().collect()
}

fn holds(process: &Path, mount: &Path) -> bool {
    let inside = |link: &Path| fs::read_link(link).is_ok_and(|target| target.starts_with(mount));
    FOLDER_LINKS.iter().any(|link| inside(&process.join(link)))
        || fs::read_dir(process.join("fd")).is_ok_and(|open| open.flatten().any(|file| inside(&file.path())))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::using;

    #[test]
    fn a_program_working_in_the_folder_and_one_with_an_open_file_are_found() {
        let dir = crate::tests::fixture("busy-programs").canonicalize().unwrap();
        let sub = dir.join("sub");
        assert_eq!(using(&sub), Vec::<String>::new());
        let mut sleeper = Command::new("sleep").arg("30").current_dir(&sub).spawn().unwrap();
        let by_folder = using(&sub);
        let file = std::fs::File::open(dir.join("a.txt")).unwrap();
        let mut reader = Command::new("sleep").arg("30").stdin(file).spawn().unwrap();
        let by_file = using(&dir.join("a.txt"));
        for child in [&mut sleeper, &mut reader] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
        // a parallel test that starts a program holds our open file for a moment too, between fork and exec
        for found in [by_folder, by_file] {
            assert!(found.iter().any(|name| name == "sleep"), "{found:?}");
        }
    }
}
