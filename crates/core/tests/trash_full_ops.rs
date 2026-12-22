//! Trashing a file on a full small file system (`/dev/shm`): the trash info cannot be written there, and the file must
//! still end up either in place or whole in a trash, never lost; a failed trashing leaves no sidecar or placeholder
//! in the trash.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::MetadataExt,
    path::Path,
};

use mykrut_core::{disk_space, file_ops::move_to_trash, trash_io};

mod common;

const CHUNK: usize = 1 << 20;

/// Writes `path` until the file system is full.
fn fill(path: &Path) {
    let mut file = File::create(path).unwrap();
    let chunk = vec![0x5A_u8; CHUNK];
    while file.write_all(&chunk).is_ok() {}
    let mut byte = [0x5A_u8; 1];
    while file.write_all(&byte).is_ok() {
        byte[0] = byte[0].wrapping_add(1);
    }
}

// One test, so the environment is set before anything else in this binary reads it.
#[test]
fn failed_trashing_loses_nothing_and_leaves_nothing_behind() {
    let root = common::scratch("trash-full");
    // SAFETY: the only test of this binary sets it first, before anything reads the environment.
    unsafe { std::env::set_var("XDG_DATA_HOME", root.join("data")) };
    a_file_that_cannot_leave_its_folder_leaves_nothing_in_the_trash(&root);
    a_file_trashed_on_a_full_file_system_is_never_lost(&root);
    fs::remove_dir_all(&root).unwrap();
}

fn a_file_trashed_on_a_full_file_system_is_never_lost(root: &Path) {
    let shm = Path::new("/dev/shm");
    let other = fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(root).unwrap().dev());
    if !other || disk_space::query(shm).is_none_or(|space| space.free > 1 << 30) {
        eprintln!("skipped: no small second file system at /dev/shm");
        return;
    }
    let far = common::scratch_in(shm, "mykrut-trash-full");
    let victim = far.join("precious.txt");
    fs::write(&victim, b"precious contents").unwrap();
    let filler = far.join("filler");
    fill(&filler);
    let result = move_to_trash([&victim]);
    fs::remove_file(&filler).unwrap();
    eprintln!("trash result: {result:?}");
    let in_place = fs::read(&victim).ok();
    let in_home = fs::read(trash_io::trash_files_dir().unwrap().join("precious.txt")).ok();
    // SAFETY: getuid has no preconditions.
    let volume_can = shm.join(format!(".Trash-{}", unsafe { libc::getuid() }));
    let in_volume = fs::read(volume_can.join("files/precious.txt")).ok();
    eprintln!("in place {in_place:?}, home trash {in_home:?}, volume trash {in_volume:?}");
    let whole = |found: &Option<Vec<u8>>| found.as_deref() == Some(b"precious contents".as_slice());
    assert!(
        whole(&in_place) || whole(&in_home) || whole(&in_volume),
        "the file is gone"
    );
    if result.is_ok() {
        assert!(in_place.is_none(), "reported trashed but still in place");
        assert!(whole(&in_home) || whole(&in_volume));
    } else {
        assert!(whole(&in_place), "an error must leave the file where it was");
        let info = volume_can.join("info/precious.txt.trashinfo");
        assert!(
            !info.exists(),
            "no half-written trash info left behind: {:?}",
            fs::read(&info)
        );
    }
    let _ = fs::remove_file(volume_can.join("files/precious.txt"));
    let _ = fs::remove_file(volume_can.join("info/precious.txt.trashinfo"));
    fs::remove_dir_all(&far).unwrap();
}

fn a_file_that_cannot_leave_its_folder_leaves_nothing_in_the_trash(root: &Path) {
    use std::os::unix::fs::PermissionsExt;

    // SAFETY: getuid has no preconditions.
    if unsafe { libc::getuid() } == 0 {
        eprintln!("skipped: root may remove from a read-only folder");
        return;
    }
    let data = root.join("data");
    let locked = root.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("stuck.txt"), b"stuck").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let result = move_to_trash([locked.join("stuck.txt")]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err(), "{result:?}");
    assert_eq!(fs::read(locked.join("stuck.txt")).unwrap(), b"stuck");
    for sub in ["files", "info"] {
        let left: Vec<_> = fs::read_dir(data.join("Trash").join(sub))
            .map(|dir| dir.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        assert!(left.is_empty(), "left in {sub}: {left:?}");
    }
}
