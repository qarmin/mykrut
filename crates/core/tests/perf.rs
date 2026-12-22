//! Release-mode measurements of the core alone: `cargo test --release -p mykrut-core --test perf -- --ignored
//! --nocapture` (listing needs `PERF_DIR` or `tmp/perf_dir`, see `docs/results/PERFORMANCE.md`).
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::{io::Write, path::PathBuf, time::Instant};

use mykrut_core::{CancelFlag, LocalFs, Op, delete_with_progress, run_copy};

fn rss_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(0.0, |kb| kb / 1024.0)
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
#[ignore = "benchmark, needs PERF_DIR with many files"]
fn listing() {
    let dir = std::env::var_os("PERF_DIR").map_or_else(|| workspace().join("tmp/perf_dir"), PathBuf::from);
    let rss0 = rss_mb();
    let first = LocalFs::list_sync(&dir).unwrap();
    let rss1 = rss_mb();
    let t = Instant::now();
    let copy = first.clone();
    let clone_ms = t.elapsed().as_secs_f64() * 1000.0;
    drop((first, copy));
    let best = (0..7)
        .map(|_| {
            let t = Instant::now();
            drop(LocalFs::list_sync(&dir).unwrap());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::MAX, f64::min);
    println!(
        "list_sync best of 7 {best:.1} ms, first listing RSS +{:.1} MB, clone {clone_ms:.1} ms, entry {} B",
        rss1 - rss0,
        std::mem::size_of::<mykrut_core::FileEntry>()
    );
}

#[test]
#[ignore = "benchmark, writes 512 MiB below tmp/test_out"]
fn copy_speed() {
    const MIB: usize = 1 << 20;
    const SIZE_MIB: usize = 512;
    let dir = workspace().join("tmp/test_out/core_perf_copy");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let src = dir.join("src.bin");
    let chunk: Vec<u8> = (0..MIB).map(|i| (i * 7 % 251) as u8).collect();
    let mut file = std::fs::File::create(&src).unwrap();
    for _ in 0..SIZE_MIB {
        file.write_all(&chunk).unwrap();
    }
    drop(file);
    for round in 0..3 {
        let _ = std::fs::remove_file(dir.join("out/src.bin"));
        let t = Instant::now();
        let out = run_copy(
            std::slice::from_ref(&src),
            &dir.join("out"),
            Op::Copy,
            &CancelFlag::new(),
            |_| {},
        );
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(out.succeeded, 1);
        println!(
            "copy {SIZE_MIB} MiB round {round}: {:.0} ms = {:.0} MB/s",
            secs * 1000.0,
            SIZE_MIB as f64 / secs
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "benchmark, writes 20k small files below tmp/test_out"]
fn copy_many_small_files() {
    const FILES: usize = 20_000;
    const PER_FOLDER: usize = 1000;
    let dir = workspace().join("tmp/test_out/core_perf_small");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    for i in 0..FILES {
        let folder = src.join(format!("d{}", i / PER_FOLDER));
        if i % PER_FOLDER == 0 {
            std::fs::create_dir_all(&folder).unwrap();
        }
        std::fs::write(folder.join(format!("f{i}.txt")), format!("file {i}\n")).unwrap();
    }
    for round in 0..3 {
        let out = dir.join(format!("out{round}"));
        std::fs::create_dir_all(&out).unwrap();
        let mut events = 0u64;
        let t = Instant::now();
        let outcome = run_copy(std::slice::from_ref(&src), &out, Op::Copy, &CancelFlag::new(), |_| {
            events += 1;
        });
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(outcome.succeeded, 1, "{:?}", outcome.errors);
        let cp_out = dir.join(format!("cp{round}"));
        let t = Instant::now();
        let status = std::process::Command::new("cp")
            .arg("-a")
            .arg(&src)
            .arg(&cp_out)
            .status()
            .unwrap();
        let cp_ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(status.success());
        println!(
            "copy {FILES} small files round {round}: {ms:.0} ms ({:.1} us per file, {events} progress events), cp -a {cp_ms:.0} ms",
            ms * 1000.0 / FILES as f64
        );
    }
    let moved = dir.join("moved");
    std::fs::create_dir(&moved).unwrap();
    let t = Instant::now();
    let outcome = run_copy(std::slice::from_ref(&src), &moved, Op::Move, &CancelFlag::new(), |_| {});
    assert_eq!(outcome.succeeded, 1, "{:?}", outcome.errors);
    println!(
        "move of the {FILES} file folder within the file system: {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn small_files_tree(src: &std::path::Path, files: usize, per_folder: usize) {
    for i in 0..files {
        let folder = src.join(format!("d{}", i / per_folder));
        if i % per_folder == 0 {
            std::fs::create_dir_all(&folder).unwrap();
        }
        std::fs::write(folder.join(format!("f{i}.txt")), format!("file {i}\n")).unwrap();
    }
}

#[test]
#[ignore = "benchmark, writes 3 x 3 x 20k small files below tmp/test_out"]
fn delete_many_small_files() {
    const FILES: usize = 20_000;
    const PER_FOLDER: usize = 1000;
    let dir = workspace().join("tmp/test_out/core_perf_delete");
    let _ = std::fs::remove_dir_all(&dir);
    for round in 0..3 {
        let ours = dir.join(format!("ours{round}"));
        let std_tree = dir.join(format!("std{round}"));
        let rm_tree = dir.join(format!("rm{round}"));
        for tree in [&ours, &std_tree, &rm_tree] {
            small_files_tree(tree, FILES, PER_FOLDER);
        }
        let mut events = 0u64;
        let t = Instant::now();
        let outcome = delete_with_progress(std::slice::from_ref(&ours), &CancelFlag::new(), |_| events += 1);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        let t = Instant::now();
        std::fs::remove_dir_all(&std_tree).unwrap();
        let std_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        assert!(
            std::process::Command::new("rm")
                .arg("-rf")
                .arg(&rm_tree)
                .status()
                .unwrap()
                .success()
        );
        let rm_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "delete {FILES} small files round {round}: {ms:.0} ms ({events} progress events), std remove_dir_all {std_ms:.0} ms, rm -rf {rm_ms:.0} ms"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "benchmark, trashes 5000 files into a trash below tmp/test_out (run it alone: it sets XDG_DATA_HOME)"]
fn trash_many_files() {
    const FILES: usize = 5000;
    let dir = workspace().join("tmp/test_out/core_perf_trash");
    let _ = std::fs::remove_dir_all(&dir);
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    // SAFETY: run alone (the filter selects this test only); nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("XDG_DATA_HOME", dir.join("data")) };
    let paths: Vec<PathBuf> = (0..FILES).map(|i| work.join(format!("f{i}.txt"))).collect();
    for p in &paths {
        std::fs::write(p, b"x").unwrap();
    }
    let t = Instant::now();
    mykrut_core::move_to_trash(&paths).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "trash {FILES} files: {ms:.0} ms ({:.0} us per file)",
        ms * 1000.0 / FILES as f64
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where a grid thumbnail of a photo goes when the cache has none: the scaled decode, the PNG written to the cache,
/// and the PNG decoded again for the screen. Uses `PERF_THUMB_SRC` or `tmp/perf_grid_images/p0000.jpg` (the app's
/// `grid_thumbnails` writes it; synthetic, so not photo-like for the PNG encoder).
#[test]
#[ignore = "benchmark, needs tmp/perf_grid_images"]
fn thumbnail_steps() {
    let src = std::env::var_os("PERF_THUMB_SRC")
        .map_or_else(|| workspace().join("tmp/perf_grid_images/p0000.jpg"), PathBuf::from);
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    for side in [128u32, 256, 512, 1024] {
        let best = |f: &mut dyn FnMut()| {
            (0..9)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    ms(t)
                })
                .fold(f64::MAX, f64::min)
        };
        let thumb = imagia::thumbnail_file(&src, side, side).unwrap();
        let png = thumb.image.to_png().unwrap();
        let decode = best(&mut || drop(imagia::thumbnail_file(&src, side, side).unwrap()));
        let encode = best(&mut || drop(thumb.image.to_png().unwrap()));
        let fast = imagia::Encode::PngWith {
            level: 1,
            filter: imagia::PngFilter::Adaptive,
        };
        let encode_fast = best(&mut || drop(thumb.image.encode(fast).unwrap()));
        let fast_len = thumb.image.encode(fast).unwrap().len();
        let shown = side.min(256);
        let again = best(&mut || drop(imagia::thumbnail_image(&png, shown, shown).unwrap()));
        println!(
            "{side:>4} px: scaled decode {decode:.2} ms, png encode {encode:.2} ms ({} KB, level 1 {encode_fast:.2} ms {} KB), png decode for {shown} px {again:.2} ms",
            png.len() / 1024,
            fast_len / 1024
        );
    }
}

/// The type of a file by its name, as the listing asks for every entry: the shared-mime-info lookup against
/// `mime_guess`, alternating in one run so the machine's load hits both alike.
#[test]
#[ignore = "benchmark"]
fn mime_by_name() {
    const NAMES: usize = 100_000;
    let exts = [
        "txt",
        "jpg",
        "tar.gz",
        "rs",
        "PNG",
        "pdf",
        "unknownext",
        "sh",
        "mp4",
        "json",
    ];
    let names: Vec<String> = (0..NAMES)
        .map(|i| format!("file_{i}.{}", exts[i % exts.len()]))
        .collect();
    mykrut_core::mime_db::mime_by_name("warm.txt");
    let (mut db_ms, mut guess_ms) = (f64::MAX, f64::MAX);
    for _ in 0..5 {
        let t = Instant::now();
        let found = names
            .iter()
            .filter(|n| mykrut_core::mime_db::mime_by_name(n).is_some())
            .count();
        db_ms = db_ms.min(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(found);
        let t = Instant::now();
        let found = names
            .iter()
            .filter(|n| mime_guess::from_path(n).first_raw().is_some())
            .count();
        guess_ms = guess_ms.min(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(found);
    }
    println!("{NAMES} names, best of 5: shared-mime-info {db_ms:.1} ms, mime_guess {guess_ms:.1} ms");
}
