//! Release-mode measurements on a huge directory: `PERF_DIR=... cargo test --release -p mykrut perf -- --ignored --nocapture`.
#![expect(clippy::print_stdout, reason = "benchmark output")]

use std::{path::PathBuf, time::Instant};

use zelazo::app::{Key, Modifiers};

use crate::{listing::SortKey, model::Msg, tests::harness};

/// Measured as a window runs: the view kept after `Task::keep_view` is not built again to check it.
fn perf_harness(dir: &std::path::Path) -> zelazo::test::Harness<crate::model::FileManager> {
    let mut h = harness(dir);
    h.runtime_mut().check_kept_views(false);
    // like the app without --control: the log holds every message, so a listing taken by value would be copied
    h.runtime_mut().keep_log(false);
    h
}

fn rss_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(0.0, |kb| kb / 1024.0)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "benchmark, needs PERF_DIR with many files"]
fn large_directory() {
    let dir = PathBuf::from(std::env::var("PERF_DIR").unwrap_or_else(|_| "../tmp/perf_dir".to_owned()));
    let dir = dir.canonicalize().unwrap();
    let t = Instant::now();
    let listed = mykrut_core::LocalFs::list_sync(&dir).unwrap();
    println!("list_sync          {:>8.1} ms  ({} entries)", ms(t), listed.len());
    drop(listed);

    let rss0 = rss_mb();
    let t = Instant::now();
    let mut h = perf_harness(&dir);
    println!("open + list + settle {:>6.1} ms", ms(t));
    let t = Instant::now();
    h.frame().unwrap();
    println!(
        "first frame        {:>8.1} ms  (rows built: {:?})",
        ms(t),
        h.stats().map(|s| s.nodes).ok()
    );
    println!("rss                {:>8.1} MB (+{:.1})", rss_mb(), rss_mb() - rss0);

    let t = Instant::now();
    for key in [SortKey::Size, SortKey::Modified, SortKey::Name] {
        h.send(Msg::SortBy(key));
        h.settle();
    }
    println!("3x sort+settle     {:>8.1} ms", ms(t));

    let t = Instant::now();
    h.send(Msg::ShowHidden(true));
    h.settle();
    println!("toggle hidden      {:>8.1} ms", ms(t));

    let t = Instant::now();
    let steps = 60;
    for _ in 0..steps {
        h.scroll("files-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
    println!(
        "scroll frame       {:>8.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );

    let t = Instant::now();
    for _ in 0..steps {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
        h.frame().unwrap();
    }
    println!(
        "key-down frame     {:>8.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );
    if std::env::var_os("PERF_STAGES").is_some() {
        let profile = h
            .profile(30, |h, _| {
                h.press_key(Key::Down, Modifiers::NONE).unwrap();
            })
            .unwrap();
        println!("key-down stages:\n{profile}");
    }

    // A window repaints only the damaged regions; tests render every frame whole and check the repaint against it.
    h.set_raster(zelazo::test::Raster::Incremental);
    let t = Instant::now();
    for _ in 0..steps {
        h.scroll("files-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
    println!(
        "scroll frame, window {:>6.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );
    let t = Instant::now();
    for _ in 0..steps {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
        h.frame().unwrap();
    }
    println!(
        "key-down, window   {:>8.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );
    h.set_raster(zelazo::test::Raster::Checked);

    let t = Instant::now();
    h.send(Msg::SelectAll);
    h.frame().unwrap();
    println!("select all + frame {:>8.1} ms", ms(t));

    let t = Instant::now();
    h.send(Msg::ToggleView);
    h.settle();
    h.frame().unwrap();
    println!("switch to grid     {:>8.1} ms", ms(t));
    let t = Instant::now();
    for _ in 0..steps {
        h.scroll("grid-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
    println!(
        "grid scroll frame  {:>8.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );
    if std::env::var_os("PERF_STAGES").is_some() {
        let profile = h
            .profile(30, |h, _| {
                h.scroll("grid-0", 0.0, 280.0).unwrap();
            })
            .unwrap();
        println!("grid scroll stages:\n{profile}");
    }
    h.send(Msg::ToggleView);
    h.settle();
    h.send(Msg::ToggleSplit);
    h.settle();
    h.frame().unwrap();
    let t = Instant::now();
    for _ in 0..steps {
        h.scroll("files-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
    println!(
        "split scroll frame {:>8.2} ms avg over {steps}",
        ms(t) / f64::from(steps)
    );
    println!("rss end            {:>8.1} MB", rss_mb());
}

#[test]
#[ignore = "benchmark, writes tmp/perf_images"]
fn thumbnail_throughput() {
    use mykrut_core::{ThumbSize, display_thumbnail, generate_or_fail};
    use rayon::prelude::*;

    crate::tests::isolate_cache();
    let dir = PathBuf::from("../tmp/perf_images");
    std::fs::create_dir_all(&dir).unwrap();
    let count = 200usize;
    let (w, h) = (4000u32, 3000u32);
    let t = Instant::now();
    let paths = write_test_jpegs(&dir, count, w, h);
    println!("generated {count} jpegs {w}x{h} in {:.1} s", t.elapsed().as_secs_f64());

    for (label, threads) in [("1 thread", 1usize), ("4 threads", 4), ("all cores", 0)] {
        let cache = crate::tests::test_root().join(format!("mykrut-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(cache.join("thumbnails"));
        let _ = std::fs::remove_dir_all(cache.join("mykrut"));
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let t = Instant::now();
        let ok = pool.install(|| {
            paths
                .par_iter()
                .filter(|p| generate_or_fail(p, ThumbSize::Normal, "mykrut-bench").is_some())
                .count()
        });
        let secs = t.elapsed().as_secs_f64();
        println!(
            "thumbs 128px {label:>10}: {ok} in {secs:.2} s = {:.0}/s",
            ok as f64 / secs
        );
    }
    let t = Instant::now();
    let ok = paths
        .iter()
        .filter(|p| generate_or_fail(p, ThumbSize::Normal, "mykrut-bench").is_some())
        .count();
    println!(
        "cache hits {ok} serial: {:.1} ms ({:.0} us each)",
        ms(t),
        ms(t) * 1000.0 / ok as f64
    );
    // what a grid job does with the default size: the 512 px cache entry, 256 px pixels for the screen; "read back"
    // decodes the cache PNG it just wrote, as grid jobs did before display_thumbnail
    let read_back = |p: &PathBuf| {
        generate_or_fail(p, ThumbSize::XLarge, "mykrut-bench")
            .and_then(|thumb| imagia::thumbnail_file(thumb, 256, 256).ok())
            .is_some()
    };
    let display = |p: &PathBuf| display_thumbnail(p, ThumbSize::XLarge, "mykrut-bench", 256).is_some();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap();
    let passes: [(&str, bool, &(dyn Fn(&PathBuf) -> bool + Sync)); 3] = [
        ("made, read back", true, &read_back),
        ("made", true, &display),
        ("cached", false, &display),
    ];
    for (pass, cold, job) in passes {
        if cold {
            let cache = crate::tests::test_root().join(format!("mykrut-cache-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(cache.join("thumbnails"));
        }
        let t = Instant::now();
        let ok = pool.install(|| paths.par_iter().filter(|p| job(p)).count());
        let secs = t.elapsed().as_secs_f64();
        println!(
            "grid jobs 512px->256px {pass:>15}, 4 threads: {ok} in {secs:.2} s = {:.0}/s",
            ok as f64 / secs
        );
    }
}

/// `count` distinct JPEG photos of `w` x `h` in `dir`, written only when missing.
fn write_test_jpegs(dir: &std::path::Path, count: usize, w: u32, h: u32) -> Vec<PathBuf> {
    use imagia::{ColorType, Encode, Image, Subsampling};
    use rayon::prelude::*;

    std::fs::create_dir_all(dir).unwrap();
    let paths: Vec<PathBuf> = (0..count).map(|i| dir.join(format!("p{i:04}.jpg"))).collect();
    paths.par_iter().enumerate().for_each(|(i, p)| {
        if p.exists() {
            return;
        }
        let mut data = vec![0u8; (w * h * 3) as usize];
        for (n, px) in data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = ((n as u32 % w) as usize, (n as u32 / w) as usize);
            px.copy_from_slice(&[
                ((x + i * 7) % 256) as u8,
                ((y * 2 + i) % 256) as u8,
                ((x ^ y) % 256) as u8,
            ]);
        }
        let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
        let jpeg = image
            .encode(Encode::Jpeg {
                quality: 85,
                subsampling: Subsampling::S420,
            })
            .unwrap();
        std::fs::write(p, jpeg).unwrap();
    });
    paths
}

/// Scrolls the grid through a folder of photos screen by screen, waiting at each screen until its thumbnails are
/// in: how long a screen takes to fill (cold: generated into the cache, warm: read from it) and the memory it ends with.
#[test]
#[ignore = "benchmark, writes tmp/perf_grid_images"]
fn grid_thumbnails() {
    let count = std::env::var("PERF_IMAGES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let dir = PathBuf::from("../tmp/perf_grid_images");
    let t = Instant::now();
    write_test_jpegs(&dir, count, 1600, 1200);
    println!("{count} jpegs 1600x1200 ready in {:.1} s", t.elapsed().as_secs_f64());
    let dir = dir.canonicalize().unwrap();
    crate::tests::isolate_cache();
    let cache = crate::tests::test_root().join(format!("mykrut-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(cache.join("thumbnails"));
    for pass in ["cold", "warm"] {
        let rss0 = rss_mb();
        let mut h = perf_harness(&dir);
        h.send(Msg::ToggleView);
        h.settle();
        h.frame().unwrap();
        let t = Instant::now();
        let mut screens = 0u32;
        let mut slowest = 0.0f64;
        loop {
            let screen = Instant::now();
            assert!(
                h.wait_until(std::time::Duration::from_secs(60), |app| {
                    let tab = app.tab();
                    tab.visible
                        .clone()
                        .filter_map(|i| tab.entry(i))
                        .all(|e| app.thumbs.ready(&e.path).is_some())
                }),
                "thumbnails did not finish"
            );
            h.frame().unwrap();
            slowest = slowest.max(ms(screen));
            screens += 1;
            let visible_end = h.app().tab().visible.end;
            if visible_end >= h.app().tab().len() {
                break;
            }
            h.scroll("grid-0", 0.0, 560.0).unwrap();
            h.frame().unwrap();
        }
        println!(
            "{pass}: {screens} screens in {:.0} ms ({:.1} ms per screen, slowest {slowest:.0} ms), thumbs kept {:.1} MB, rss {:.1} MB (+{:.1})",
            ms(t),
            ms(t) / f64::from(screens),
            h.app().thumbs.used_bytes() as f64 / 1048576.0,
            rss_mb(),
            rss_mb() - rss0
        );
    }
}

/// Frames only, for a profiler: `valgrind --tool=callgrind --collect-atstart=no --toggle-collect='*profiled_frames*'`
/// on the `rdebug` test binary with `frame_profile --ignored`.
#[test]
#[ignore = "profiling target, needs PERF_DIR with many files"]
fn frame_profile() {
    let dir = PathBuf::from(std::env::var("PERF_DIR").unwrap_or_else(|_| "../tmp/perf_dir".to_owned()));
    let mut h = perf_harness(&dir.canonicalize().unwrap());
    h.frame().unwrap();
    h.set_raster(zelazo::test::Raster::Incremental);
    profiled_frames(&mut h, 30);
}

#[inline(never)]
fn profiled_frames(h: &mut zelazo::test::Harness<crate::model::FileManager>, steps: u32) {
    for _ in 0..steps {
        h.press_key(Key::Down, Modifiers::NONE).unwrap();
        h.frame().unwrap();
        h.scroll("files-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
}

/// Like [`frame_profile`] for the grid view: callgrind target `*profiled_grid_frames*`.
#[test]
#[ignore = "profiling target, needs PERF_DIR with many files"]
fn grid_frame_profile() {
    let dir = PathBuf::from(std::env::var("PERF_DIR").unwrap_or_else(|_| "../tmp/perf_dir".to_owned()));
    let mut h = perf_harness(&dir.canonicalize().unwrap());
    h.send(Msg::ToggleView);
    h.settle();
    h.frame().unwrap();
    h.set_raster(zelazo::test::Raster::Incremental);
    profiled_grid_frames(&mut h, 30);
}

#[inline(never)]
fn profiled_grid_frames(h: &mut zelazo::test::Harness<crate::model::FileManager>, steps: u32) {
    for _ in 0..steps {
        h.scroll("grid-0", 0.0, 280.0).unwrap();
        h.frame().unwrap();
    }
}

/// Where the start of a window on a big folder goes: model, harness (fonts, theme), listing, folder counts.
#[test]
#[ignore = "benchmark, needs PERF_DIR with many files"]
fn startup_split() {
    use zelazo::test::Harness;
    let dir = PathBuf::from(std::env::var("PERF_DIR").unwrap_or_else(|_| "../tmp/perf_dir".to_owned()));
    let dir = dir.canonicalize().unwrap();
    crate::tests::isolate_cache();
    let t = Instant::now();
    let mut app = crate::model::FileManager::new(dir);
    app.tab_mut().mode = crate::tab::ViewMode::List;
    println!("FileManager::new   {:>8.1} ms", ms(t));
    let inbox = app.inbox.clone();
    let shared = app.thumbs.shared.clone();
    let t = Instant::now();
    let theme = crate::settings_ui::theme_for(app.look, app.dark_theme, app.text_scale());
    let mut h = Harness::new(app)
        .theme(theme)
        .size(900, 600)
        .listen(&inbox)
        .assets(crate::icons::assets(shared));
    println!("Harness::new       {:>8.1} ms", ms(t));
    let t = Instant::now();
    h.send(Msg::Refresh);
    println!("Refresh dispatch   {:>8.1} ms", ms(t));
    let t = Instant::now();
    h.settle();
    println!("settle (listing)   {:>8.1} ms", ms(t));
    let t = Instant::now();
    h.wait_until(std::time::Duration::from_secs(20), |app| app.counts_pending() == 0);
    println!("folder counts      {:>8.1} ms", ms(t));
    let t = Instant::now();
    h.frame().unwrap();
    println!("first frame        {:>8.1} ms", ms(t));
}

/// The listing of a big folder from `Msg::Refresh` until it settles, for a profiler (callgrind
/// `--toggle-collect='*profiled_listing*'` on the `rdebug` test binary with `listing_profile --ignored`).
#[test]
#[ignore = "profiling target, needs PERF_DIR with many files"]
fn listing_profile() {
    let dir = PathBuf::from(std::env::var("PERF_DIR").unwrap_or_else(|_| "../tmp/perf_dir".to_owned()));
    let mut h = perf_harness(&dir.canonicalize().unwrap());
    profiled_listing(&mut h);
}

#[inline(never)]
fn profiled_listing(h: &mut zelazo::test::Harness<crate::model::FileManager>) {
    h.send(Msg::Refresh);
    h.settle();
}
