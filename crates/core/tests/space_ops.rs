//! The free space check before a copy, on a real small file system (`/dev/shm`, 64 MB in the container): a sparse file
//! needs only its data, a dense one too big is refused before anything is written.
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use mykrut_core::{CancelFlag, Conflict, CopyOutcome, Op, PauseFlag, disk_space, run_copy_with};

mod common;
use common::{scratch, scratch_in};

const MIB: u64 = 1 << 20;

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
    assert!(out.errors[0].message.contains("not enough free space"), "{out:?}");
    assert_eq!(landed, 0);
}
