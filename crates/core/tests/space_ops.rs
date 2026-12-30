//! The free space check before a copy, on a real small file system (`/dev/shm`, 64 MB in the container): a sparse file
//! needs only its data, a dense one too big is refused before anything is written.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, disk_space, run_copy_with};

mod common;
use common::{scratch, scratch_in};

const MIB: u64 = 1 << 20;

/// The tests share the small file system and one of them fills it: they run one at a time.
static SHM: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    SHM.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn copy(srcs: &[PathBuf], dest: &Path) -> CopyOutcome {
    run_copy_with(
        srcs,
        dest,
        Op::Copy,
        &CancelFlag::new(),
        &PauseFlag::new(),
        |_| Conflict::KeepBoth,
        |_| {},
    )
}

/// A folder on a small file system other than the scratch root's, with its free bytes; `None` when there is none.
fn small_file_system(near: &Path) -> Option<(PathBuf, u64)> {
    let shm = Path::new("/dev/shm");
    let other = fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(near).unwrap().dev());
    let free = disk_space::query(shm)?.free;
    (other && free < 1024 * MIB).then(|| (scratch_in(shm, "mykrut-space"), free))
}

#[test]
fn a_sparse_file_larger_than_the_free_space_copies_when_its_data_fits() {
    let _shm = one_at_a_time();
    let root = scratch("space-sparse");
    let Some((far, free)) = small_file_system(&root) else {
        eprintln!("skipped: no small second file system at /dev/shm");
        return;
    };
    let image = root.join("disk.img");
    let mut file = File::create(&image).unwrap();
    file.seek(SeekFrom::Start(free / 2)).unwrap();
    file.write_all(&[7; 8192]).unwrap();
    file.set_len(free + 256 * MIB).unwrap();
    drop(file);
    if fs::metadata(&image).unwrap().blocks() * 512 >= free {
        eprintln!("skipped: the scratch file system does not keep holes");
        return;
    }
    let out = copy(std::slice::from_ref(&image), &far);
    let copied = fs::metadata(far.join("disk.img"));
    let middle = File::open(far.join("disk.img")).ok().map(|mut file| {
        let mut byte = [0];
        file.seek(SeekFrom::Start(free / 2)).unwrap();
        file.read_exact(&mut byte).unwrap();
        byte[0]
    });
    let _ = fs::remove_dir_all(&far);
    assert!(out.errors.is_empty(), "{out:?}");
    assert_eq!(copied.unwrap().len(), free + 256 * MIB);
    assert_eq!(middle, Some(7));
}

#[test]
fn a_dense_file_larger_than_the_free_space_is_refused_before_writing() {
    let _shm = one_at_a_time();
    let root = scratch("space-dense");
    let Some((far, free)) = small_file_system(&root) else {
        eprintln!("skipped: no small second file system at /dev/shm");
        return;
    };
    let big = root.join("big.bin");
    let chunk = vec![1u8; MIB as usize];
    let mut file = File::create(&big).unwrap();
    for _ in 0..=free.div_ceil(MIB) {
        file.write_all(&chunk).unwrap();
    }
    drop(file);
    let out = copy(std::slice::from_ref(&big), &far);
    let landed = fs::read_dir(&far).unwrap().count();
    let _ = fs::remove_dir_all(&far);
    let _ = fs::remove_file(&big);
    assert_eq!((out.succeeded, out.errors.len()), (0, 1), "{out:?}");
    assert!(out.errors[0].message().contains("not enough free space"), "{out:?}");
    assert_eq!(landed, 0);
}

/// Small files take a whole page each on tmpfs, so the check (which counts their bytes) lets through a copy that fills
/// the disk on the way: the files that fit are whole, the one that did not is not left half written, and the copy
/// stops there with one error instead of one per remaining file.
#[test]
fn a_disk_that_fills_during_the_copy_leaves_no_partial_file() {
    let _shm = one_at_a_time();
    let root = scratch("space-fills");
    let Some((far, free)) = small_file_system(&root) else {
        eprintln!("skipped: no small second file system at /dev/shm");
        return;
    };
    let src = root.join("many");
    fs::create_dir_all(&src).unwrap();
    for i in 0..200 {
        fs::write(src.join(format!("f{i:03}.txt")), vec![b'x'; 1000]).unwrap();
    }
    let filler = far.join("filler");
    let room = 100 * 4096;
    let mut file = File::create(&filler).unwrap();
    let chunk = vec![0u8; MIB as usize];
    let mut left = free.saturating_sub(room);
    while left > 0 {
        let n = left.min(MIB);
        if file.write_all(&chunk[..n as usize]).is_err() {
            break;
        }
        left -= n;
    }
    drop(file);
    let out = copy(std::slice::from_ref(&src), &far);
    let copied: Vec<(String, u64)> = fs::read_dir(far.join("many"))
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                e.metadata().unwrap().len(),
            )
        })
        .collect();
    let _ = fs::remove_dir_all(&far);
    assert_eq!(out.errors.len(), 1, "{out:?}");
    assert!(out.errors[0].message().contains("destination is full"), "{out:?}");
    assert!(!out.cancelled);
    assert!(!copied.is_empty() && copied.len() < 200, "{copied:?}");
    assert!(copied.iter().all(|(_, len)| *len == 1000), "{copied:?}");
}
