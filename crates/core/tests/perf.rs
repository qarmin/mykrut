//! Release-mode measurements of the core alone: `cargo test --release -p mykrut-core --test perf -- --ignored
//! --nocapture` (listing needs `PERF_DIR` or `tmp/perf_dir`, see `docs/results/PERFORMANCE.md`).
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::{io::Write, path::PathBuf, time::Instant};

use mykrut_core::{CancelFlag, LocalFs, Op, run_copy};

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
