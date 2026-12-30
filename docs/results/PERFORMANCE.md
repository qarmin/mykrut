# Performance

Measurements of the zelazo based UI, taken with the in-tree benchmarks in `app/src/perf.rs` (ignored tests, release profile, headless harness with the CPU rasteriser, 24 core desktop, warm dentry cache). Reproduce with:

```
seq 1 100000 | sed 's/^/file_/; s/$/.txt/' | (mkdir -p tmp/perf_dir && cd tmp/perf_dir && xargs touch)
cargo test --release -p mykrut large_directory -- --ignored --nocapture
cargo test --release -p mykrut thumbnail_throughput -- --ignored --nocapture
```

`PERF_STAGES=1` also prints where the time of a key-down and a grid scroll frame goes (view, layout, scene, raster; `Harness::profile`). `perf` needs `perf_event_paranoid` below 2, which the container does not allow, so the stage split and temporary timers are the profiling tools here.

## A walk through the whole application (`just perf`)

`app/src/perf_scenarios.rs` opens folders of 10 000 and 100 000 files, scrolls, points, moves the cursor, sorts, selects, zooms, searches, splits, opens menus and dialogs, expands the folder tree, switches tabs, waits for thumbnails and builds a frame of every registered screen, three rounds in all, and times every step with the stages of its frame (zelazo `StepRecorder`). `just perf` runs it in release mode (about 45 s after the build) and writes `tmp/perf/last/summary.txt`; `just perf --baseline tmp/perf/OTHER` adds the ratio to an earlier run. Window of 1400x900, the CPU renderer painting only what changed; a window on the GPU does not have the raster part.

Median of a step in ms, on the shared 12 core machine under a load average of 22 to 26, so the numbers are an upper bound and differences below about 30% mean nothing:

| step | 10k files | 100k files |
|---|---|---|
| wheel step, list / grid / compact | 6.2 / 8.6 / 10.8 | 6.2 / 8.5 / 10.5 |
| cursor down, list / grid / compact | 2.7 / 8.7 / 4.3 | 3.0 / 8.4 / 4.3 |
| pointer over the rows of the list | 1.6 | 1.5 |
| wheel step in a split view | 5.3 | 5.2 |
| item menu opens | 14.4 | 12.6 |
| sort | 21 | 176 |
| select all | - | 98 |
| folder opens until it is listed whole | 46 | 309 |

A frame costs the same in a folder ten times as big. Opening a dialog takes 27 to 41 ms and the menu bar 21 ms, two thirds of it painting the dimmed window on the CPU. A wheel step over pictures takes 18 ms, 13 of them painting. A search ends about 0.3 s after the last key, 0.25 s of which is the pause it waits for.

Found by the first run and fixed (one round before, load 28 to 32; three rounds after, load 22 to 26):

| step | before | after |
|---|---|---|
| right click on an item among 100k | 605 ms | 13 ms |
| zoom step, 10k / 100k | 156 / 174 ms | 1.5 / 1.5 ms |
| switch to grid / compact view, 100k | 290 / 337 ms | 11 / 12 ms |
| show hidden files, 100k | 407 ms | 74 ms |

- The menu asked for the selected entries several times while it was built, also in every frame it was open, and each time every path of the folder was hashed. Star and pin now look at the selection alone, and up to 8 selected items are found by comparing whole strings, stopping at the last one.
- Every change of a setting (zoom, view, sort order, sidebar width at each step of a drag) waited on the UI thread for the disk to confirm the write (`fsync`). The settings are written by a worker now (`write_later.rs`), only the last of several waiting versions.

## Directory with 100 000 files (list view, 900x600 window)

| step | first measurement | after fixes |
|---|---|---|
| `LocalFs::list_sync` (read_dir + metadata) | 633 ms | 55 ms |
| open tab + list + sort + settle | 785 ms | 75 ms |
| first frame | 4.3 ms | 5.9 ms |
| three re-sorts (size, modified, name) | 441 ms | 38 ms |
| toggle hidden files | 140 ms | 12 ms |
| scroll frame (virtual list, 239 nodes) | 3.4 ms | 2.8 ms |
| keyboard step + frame | 28 ms | 2.6 ms |
| switch to grid view | 67 ms | 5.5 ms |
| grid scroll frame | 42 ms | 4.2 ms |
| RSS after listing | +74 MB | +48 MB |
| select all + frame | 36 ms | 30 ms |
| scroll frame with split view (two panes, same 100k folder) | - | 3.6 ms |

What changed:

- Listing: one `lstat` per entry (previously `stat` + `lstat` + `lstat`), done on a rayon pool after `read_dir`. Content sniffing of extensionless files (an open + read each) is skipped above 5000 entries.
- Sorting: `Tab` keeps the full listing once (`all`) and a `Vec<u32>` of visible indices (`order`) instead of a second cloned `Vec<FileEntry>`; the index vector is sorted with `par_sort_by`. Hidden-file filtering and sorting never clone an entry.
- Status bar: the selection keeps the size of each selected path (`Selection`), so the status line is O(selection) instead of scanning 100k entries with hash lookups on every update. This was the 28 ms keyboard frame and the 42 ms grid scroll frame.
- Everything runs the listing on a task thread (`Task::run`), the UI thread only does the sort and the diff of 239 visible nodes. Only the visible rows exist as nodes (`virtual_list`), so cost does not depend on the folder size.

Later added: the first 2000 entries of a bigger folder are shown while the rest is read. Not done: appending further chunks, a watcher for it, and measuring against the old Slint build (the old binary is not reproducible from this tree any more; qualitatively Slint's `ListView` also virtualises, but the model had to be rebuilt as a `VecModel` of 100k rows with an image per row, which is where the old app spent most of its time).

## Thumbnails (imagia)

200 JPEG files of 4000x3000 (12 MP), 128 px thumbnails written to the freedesktop cache, `mykrut_core::generate_or_fail`:

| threads | time | throughput |
|---|---|---|
| 1 | 1.39 s | 144 / s |
| 4 | 0.36 s | 562 / s |
| 24 | 0.13 s | 1588 / s |
| cache hit (serial) | 4.3 ms total | 21 us each |

imagia decodes JPEG with DCT-domain scaling (`thumbnail_file`), which is why a 12 MP photo costs about 7 ms. The grid view keeps at most four jobs in flight (`MAX_IN_FLIGHT` in `app/src/thumbs.rs`), loads the visible items first and a margin of 60 items around them, keeps decoded RGBA (at most 256 px) in `SharedAssets` under a memory budget (`thumb_mem_budget_mb`, default 2 GiB, 0 = unlimited) and evicts items far from the viewport first.

Where a thumbnail of a 12 MP JPEG goes (one thread, `tmp/ext/thumbbench`, best of runs): the DCT-scaled decode 8.7 ms, the resize to 128 px 0.3 ms, the PNG for the cache 1.0 ms. The scaled decode is as fast as libjpeg-turbo 2.1.5 (`djpeg -scale 1/8` of the same file 8.45 ms): at 1/8 only the entropy decoding is left, so there is nothing local to win there (a full decode is 36 ms against turbo's 22 ms, but thumbnails never do one). A JPEG whose EXIF thumbnail is at least the fitted size and of the same shape gives that one instead (imagia `thumbnail_image`): 8.2 ms -> 0.27 ms for 128 px from a 160x120 EXIF thumbnail. Camera thumbnails are usually 160x120, so this helps the 128 px size; phones that embed 512x384 also fill the default 512 px size.

Grid jobs at the default size (x-large: a 512 px cache entry, 256 px pixels kept for the screen). Steps of one thumbnail of a 3840x2160 camera JPEG (4:2:2, a restart marker after every MCU), best of 9 (`thumbnail_steps` in `crates/core/tests/perf.rs`, `PERF_THUMB_SRC=<file>`): scaled decode 5.9 ms, PNG for the cache 3.3 ms with imagia's default (its sample picks level 4 here) against 1.3 ms with fdeflate (level 1) at the same 179 KB, decoding that PNG again for the screen 1.1 ms. So:

- The cache PNG is written with level 1: same size up to 512 px, about a fifth larger at 1024 px, a third to a seventh of the time.
- `mykrut_core::display_thumbnail` hands the grid the pixels it has just written to the cache (fitted with Lanczos3) instead of decoding the PNG back.
- imagia banded a decode with restart markers over threads by the size of the output, so the 1/8 decode of that camera file (the 128 and 256 px sizes) ran on one thread: 14.3 ms, slower than a full decode (7.5 ms). It now decides by the source: 3.2 ms (imagia 82ce5c3).

Other formats (callgrind instruction counts of one thumbnail, `tmp/ext/thumbprobe`): a 2560x1440 RGBA PNG has no scaled decode, so it is decoded whole and box-averaged to 1/8 before the fit; the box step cost as much as the PNG decode (about 75 M of 200 M). It now sums the rows of a block first and keeps the sample type (imagia 5349051): 56 M, the whole thumbnail 178 M. A scaled PNG decode now averages the blocks while it reads the rows, without the full-size picture (imagia 29f370a): 140 M for the whole thumbnail, most of it inflating and unfiltering. Every format without its own size reader (WebP, GIF, BMP, QOI, AVIF, HEIF, JXL and others) was decoded twice, once by `imagia::info` to choose the scale and once for the pixels; WebP sizes now come from the headers and the other formats are decoded once and shrunk (imagia ca4163b): a 2560x1440 lossy WebP 1638 M -> 842 M, lossless 1510 M -> 778 M, a 1280x720 GIF about 210 M -> 121 M. The lossy WebP decoder was about 4 times slower than libwebp 1.5.0 (`dwebp` 30 ms, the imagia thumbnail 90 ms, best of runs on one 2560x1440 file). It reads the tokens of a block in one loop on one copy of the bit reader state now, like libwebp's `GetCoeffs` (imagia af869b0): a full decode of that photo 781 M -> 667 M instructions (`perf stat`, same pixels as before for every corpus file), and the colour conversion of a row runs with AVX2 (imagia 6948083): 634 M, about 64 ms on an idle machine; the loop filter (21%), fancy upsampling and the IDCT (9% each) are what is left. Compiling the branch-free loop filter lanes for AVX2 (imagia `with_avx2`) and an `i32` IDCT for small coefficients both cost more instructions without being faster, so neither was kept. The normal loop filter in SSE2 in the shape of libwebp's `dec_sse2.c` (16 pixels of an edge as bytes of one register, U and V of a chroma edge together, vertical edges through a transpose; imagia 23491d9): 635 M -> 506 M instructions, 70 -> 55 ms (alternating runs, best of 30 each); a 16-bit SSE2 IDCT for blocks whose coefficients stay within 2047, where it is exact (imagia 032effc): 475 M. Pixel hashes of the 84 reference files unchanged by both. SSE2 for adding the residue (475.1 -> 474.9 M) and for the fancy upsampling (the compiler already vectorises it; 475 -> 478 M) gained nothing and were dropped. The range of the bit reader normalised by a table (imagia d314e53): 463 M; the inverse DCT added straight to the prediction in SSE2 like libwebp's `TransformAdd` instead of storing an `i32` block and adding it afterwards (imagia d904ffb): 462.6 M -> 451.2 M, hashes unchanged. All blocks of a macroblock read on one copy of the bit reader state, the contexts written back only when it did not read past the end (imagia 1d47bba): 453.5 M -> 435.6 M a decode in one callgrind run of 20 decodes each, hashes unchanged. The coefficients written into one buffer reused across macroblocks instead of a 1.5 KiB array returned by value (copied several times per macroblock; imagia 1efde9e): 422.7 M. GIF, BMP and QOI sizes come from the headers too now (imagia 2ec36e6), so Properties and the thumbnail scale do not decode them. Properties read the size of a WebP from the first MiB now (a larger WebP showed no size before). Colour-managed thumbnails go through imagia's `SrgbTransform` (a table built once per profile, the last four kept): an 8-bit CMYK pixel costs 12 ns against 8 ns in moxcms (which it replaced in hayro and the thumbnails) and building the table 10 ms in both, best of runs; keeping the table took a CMYK JPEG thumbnail with a profile from 30 to 22 ms.

`grid_thumbnails` in `app/src/perf.rs` scrolls the grid through 2000 photos of 1600x1200 one screen at a time and waits at each until its thumbnails are shown (headless harness, which looks at finished jobs every 10 ms, so a screen never takes less than about 20 ms). A/B in one run, built in a worktree, alternating, load 5-13: a cold screen (thumbnails made) 132 / 123 ms before, 91 / 82 ms with the two changes above; a warm screen (from the cache) 33-36 ms in both. Memory: all 2000 thumbnails stay in memory (375 MB of 256x192 RGBA, RSS +410 MB) because the default budget `thumb_mem_budget_mb` is 2 GiB and the pixels are kept at 256 px while the grid draws them at 128 px.

## Frame cost

A frame after a scroll step is 2.7 ms (layout diff + scene + CPU raster of the damaged area) with the whole 100k listing loaded. The GPU path was not measured here (the harness rasterises on the CPU); F12 in the real window shows the same numbers with the GPU stages.

Where a frame goes (callgrind instruction counts, deterministic, so load does not matter; `frame_profile` in `app/src/perf.rs` on the `rdebug` build, 30 key-down plus 30 scroll frames over the 100k listing, about 19 M instructions per frame): CPU raster of the damaged area 62% (vello_cpu fine rasterising 33%, strip generation 12%), layout 33% (taffy flexbox), building the view 20% (the list rows 11%), key dispatch 12% (the parts overlap, since layout and the view run inside the dispatch of a key). No single function stands out: `memcpy` is the largest leaf with 7%, spread over the canvas flush, the handler table and `Element::adopt`. A faster frame needs less raster (smaller damage on scroll) or less layout (the rows are fixed height and could skip taffy), not a local fix.

Boxes as rectangles (zelazo raster-cpu `boxes.rs`): every box was one path through vello_cpu's strip generator, also a square one, and the rounded 4 px pane behind the files (658x479, filled and outlined) was redrawn whole on every scroll step, 424 k instructions for its 1 px outline alone. Square boxes now use vello_cpu's rectangle fast path (`fill_rect`, square borders as four rectangles on whole pixels) and a rounded box on whole pixels with one whole radius is drawn as rectangles plus four corner paths (within 1 level of the one path, unit test `boxes_in_pieces_match_the_one_path`). Same runs before and after (callgrind, A/B with only those files changed): `grid_frame_profile` (30 grid scroll frames) 521 M -> 397 M instructions (-24%), `frame_profile` (30 key-down + 30 scroll frames in the list) 1167 M -> 1045 M (-10%). What is left of a grid scroll frame: vello_cpu fine rasterising 34% (filling the pixels of the scrolled pane), layout 20%, building the view 18%.

Texts as one picture (zelazo raster-cpu `text_runs.rs`): the themes draw text from glyph pictures (a coverage curve other than linear), and each glyph was its own image command through vello_cpu (strips, tile commands, the nearest-neighbour painter), about a third of the raster of a list frame. A text is now composed from its glyph pictures once (kept by a hash of the shaped glyphs) and drawn as one image; pixels where two glyphs overlap round by at most one level. Same runs, only that change between the builds (callgrind): `frame_profile` 1102 M -> 851 M instructions (-23%), `grid_frame_profile` 420 M -> 404 M (-4%, the grid draws few labels per screen).

Two builds per scroll step: the list's `on_visible` sends `Msg::GridVisible`, and zelazo built the view again after any update it caused (127 builds for the 60 frames of `frame_profile`, 1.9 M instructions each). The view does not read `Tab::visible`, only the thumbnail and count pumps do. zelazo `Task::keep_view()` (an update that changed nothing the view reads; honoured after task results, the inbox, timers and rows coming into view, checked in the harness as `W-APP-007`) with `GridVisible` and `ThumbTick` returning it when the pumps started nothing (experiment in a worktree, `tmp/logs/libs/keep_view_experiment.diff`, not in the application yet): `frame_profile` 1051 M -> 959 M instructions, building the view 237 M -> 145 M, so the CPU side of a frame without the raster (what a GPU frame costs the CPU) -21%.

Where `frame_profile` goes now (mykrut 47b84eb, zelazo 00630570, keep_view adopted by the app): 703 M instructions for the 60 frames. Painting 351 M (50%, `CpuRenderer::repaint_scrolled`, almost all of it vello_cpu's fine rasterizer: image painting of the glyph-run pictures, solid alpha compositing, packing), layout 126 M (18%, `layout_frame`; taffy's flexbox of the rows and the absolute children), building the view 153 M (22%; `file_row` 68 M, about 40 rows a build), dropping the previous tree 70 M (10%; only in the harness, the window frees it on the `zelazo-discard` thread).

## Listing a big folder (instruction counts)

`Msg::Refresh` of the 100k folder until it settles (`listing_profile` in `app/src/perf.rs` under callgrind on the `rdebug` build; `startup_split` prints the wall time of each start step, about 270 ms for this step on an idle machine, model and harness creation are under 1 ms each): 789 M instructions. `trash_io::apply_deletion_times` looked up the trash can of every entry (15%); once per folder now: 688 M. What is left: merging each streamed chunk into the order 46% (`listing::merge_tail` builds the sort keys of the whole listing again for every chunk, so about 500k name foldings instead of 100k), the listing itself on the task (read_dir, lstat, entries) about 25%, cloning the entries of the chunks and the final listing about 13%. The middle chunks of `LocalFs::list_streaming` were 10k entries each, so the merges keyed 12k + 22k + ... + 92k entries; each chunk is now as big as everything listed before it (12k, 24k, 48k, 96k): 682 M -> 497 M instructions (callgrind A/B of `listing_profile`, only that change between the builds). What is left: `listed_chunk` 46% (`merge_tail` 25%, copying the chunks 9%), `listed` 24% (the final listing sorted again whole, and under the harness, which keeps the message log, a deep copy of it), the listing on the task 27%. The perf harness keeps no message log now (like the app without `--control`; with the log a listing taken by value out of its `Arc` is a deep copy). Folding each name once per listing and merging only the tail of the complete listing (mykrut fdf50e3): 496 M -> 423 M instructions (callgrind A/B, two rounds each within 0.3%; with the message log still kept the same change measured 508 M -> 528 M because of those copies). What is left: comparing names (`natural::cmp`, 26%, in the sort of each chunk and the merges), freeing (29%: the final listing held copies of the streamed chunks, so the chunk entries were freed and the same entries cloned on the task), the listing on the task 33%. `LocalFs::list_streaming` now hands the chunks over by value and returns only the entries after them (mykrut 47b84eb): 421 M -> 306 M instructions (callgrind A/B, two rounds each within 0.4%).

## Re-measured on zelazo `fxes` (umbrella crate)

Same machine, release profile: `list_sync` 57.6 ms (a first run with a cold cache gave 192 ms), first frame 6.3 ms, scroll frame 3.2 ms, grid scroll frame 4.5 ms, split scroll frame 3.5 ms; thumbnails 141 / 564 / 1474 per second on 1 / 4 / all threads, cache hit 23 us. All within noise of the numbers above (the grid scroll frame is about 0.3 ms slower than before, the list frames are the same); no regression to fix.

After chunked listing appends, drag and drop handlers on every row and cell, and the per-pane toolbar (100k files): `list_sync` 56.6 ms, first frame 5.4 ms, scroll frame 3.1 ms, grid scroll frame 4.5 ms, split scroll frame 4.0 ms (was 3.5-3.6, one `cx.size` lookup per visible row for the drop handler); no regression worth fixing.

## Local zelazo (`update`) and imagia 0.3, 12 core machine

A different machine than above (12 cores), so compare the columns with each other, not with the tables above. "before" is the first run after switching to the local path dependencies, "after" the state now.

| step | before | after | with menu bar, compact view, system icons (load average about 3) |
|---|---|---|---|
| `list_sync` | 57 ms | 57 ms | 56 ms |
| open tab + list + settle | 290 ms | 223 ms | 224 ms |
| first frame | 7.5 ms | 6.5 ms | 6.8 ms |
| three re-sorts | 113 ms | 63 ms | 57 ms |
| toggle hidden files | 33 ms | 18 ms | 19 ms |
| scroll frame | 7.0 ms | 6.2 ms | 6.3 ms |
| keyboard step + frame | 56 ms | 6.1 ms | 6.1 ms |
| scroll frame, window raster | - | - | 1.6 ms |
| keyboard step, window raster | - | - | 1.5 ms |
| select all + frame | 64 ms | 38 ms | 34 ms |
| switch to grid | 165 ms | 22 ms | 15 ms |
| grid scroll frame | 61 ms | 7.1 ms | 7.1 ms |
| split scroll frame | 36 ms | 7.3 ms | 7.7 ms |
| thumbnails 1 / 4 / 12 threads | 101 / 390 / 605 per s | 78-94 / 346-373 / 555-619 per s (load average under 2 at the start) | 75 / 374 / 636 per s |

Re-measured on the same machine after the core and zelazo work of the parallel loops (load average under 2 at the start, three runs): `list_sync` 54 ms, open + list + settle 205-210 ms, first frame 6.9 ms, three re-sorts 57 ms, toggle hidden 18 ms, scroll frame 6.1 ms, key-down 6.1 ms, window raster 1.7 ms each, select all 34 ms, switch to grid 14.4 ms, grid scroll frame 6.8-7.3 ms, split scroll frame 8.0 ms (was 7.7). No row moved beyond noise.

The frame rows render every frame whole and check the repaint of the damaged regions against it, as the tests do (`Raster::Checked`); the "window raster" rows repaint only the damaged regions (`Raster::Incremental`, what a CPU window does): a key-down damages the two changed rows and the status line, so the raster stage (about 4.5 of the 6 ms) mostly goes away. Runs under a load average of 6 to 12 (other builds on the machine) were 15 to 30% slower in every row; compare only runs on an idle machine. The single-thread thumbnail rate moves between 66 and 101 per s from run to run on this machine; imagia's `thumbnail_file` alone takes 8.5 ms on one 12 MP JPEG, the same before and after imagia's resize fix.

What changed:

- The status bar listed the selected entries by scanning the whole listing with a hash lookup per entry (`selected_entries`, 28 ms at 100k) and read every selected folder with `read_dir` on every frame. `Selection` now keeps the kind of each item next to its size, so the summary is O(selection), and folder item counts are read once per folder until the next listing. This was 49 of the 55 ms of the key-down view stage.
- Sorting compared names with `natural_lexical_cmp`, which transliterates both names on every comparison; the folded name is now made once per entry in parallel (`natural.rs`, the same order, tested against lexical-sort) before the sort.
- Chunks of a streamed listing are sorted on their own and merged into the order (`listing::merge_tail`) instead of sorting the growing listing again, and the cursor stays on its entry.
- The raster stage (4-4.5 ms of the CPU renderer in the harness) is now most of a frame.

## Core: listing memory and copy speed (A/B in one run)

Both measured as two builds run alternately in the same minute (12 core machine, load average 8 to 11 from other builds), so the comparison holds even though the absolute numbers are noisy. Benchmarks: `cargo test --release -p mykrut-core --test perf -- --ignored --nocapture` (`listing`: `LocalFs::list_sync` of `tmp/perf_dir`, best of 7, RSS of the first listing, a clone of it; `copy_speed`: `run_copy` of a 512 MiB file, page cache warm, ext4).

| step | before | after |
|---|---|---|
| listing of 100k files, RSS | 37.7 MB | 33.9 MB |
| clone of that listing | 12-21 ms | 8.5-13 ms |
| `FileEntry` size | 112 B | 104 B |
| copy of 512 MiB (ext4, cached) | ~3000 MB/s (64 KiB read/write loop) | ~3500 MB/s (`std::io::copy` in 4 MiB chunks, `copy_file_range`) |

`FileEntry::mime` became a `&'static str` (the tables of `mime_guess` and `infer`), so a listing allocates one string less per file. On btrfs and XFS `copy_file_range` reflinks, so a copy on the same file system costs almost nothing there. Of `list_sync` (about 60 ms) `read_dir` takes about 21 ms and the parallel `lstat` about 24 ms; the rest is building the entries.

## Core: copying many small files

`copy_many_small_files` in the core `perf` test: `run_copy` of a tree of 20 000 files of a few bytes (20 folders), page cache warm, ext4, against `cp -a` of the same tree in the same round (load average 7-8, so compare the ratio). Before, every finished file forced a progress event (in the application one message to the UI thread per file) and `std::io::copy` asked both files for their metadata on every call and probed `sendfile` after the end: 8 `statx`, 3 `copy_file_range` and 1 `sendfile` per file. Now small files stay within the 33 ms throttle (a file of 4 MiB or more still forces its event) and `copy_file_range` is called directly (falling back to `std::io::copy` where it is refused, and for pseudo files that answer 0 at once): 4 `statx` (prescan, source, destination, sparse check) and 2 `copy_file_range` per file; `cp -a` makes 3 `statx`/`fstat`, 2 `copy_file_range`, 4 `flistxattr`.

| | before | after |
|---|---|---|
| 20k small files, best of 3 | 681 ms (34 us per file) | 521 ms (26 us per file) |
| `cp -a` in the same rounds | 504 ms | 482 ms |
| progress events | 20 002 | 16 |
| move of that folder within the file system | 128 ms | 0.04 ms |

A move first renames every source whose name is free in the destination (`copy_progress/quick_move.rs`) and only then prescans what is left (another file system, a conflict): before, the prescan and a walk after the rename visited every file of a moved folder, seconds for a big tree on a cold cache. A renamed folder counts as one item in the progress.

Trash (`trash_many_files`: `move_to_trash` of 5000 one-byte files into a trash below `tmp/test_out`): 380-740 ms, 77-150 us per file (the trash crate writes the `.trashinfo` unbuffered, 8 `write` calls per file, and canonicalizes every path, 9 failing `readlink` calls per file); fast enough to leave as it is. One run right after the 20k file copies took 37 s, not reproduced in five later runs (probably writeback of the copies on the 95% full disk).

Permanent delete with progress (`delete_many_small_files`: `delete_with_progress` of a tree of 20 000 one-line files in 20 folders against `std::fs::remove_dir_all` and `rm -rf` of identical trees in the same round, load average 3-6): 168-176 ms with 6 progress events, `remove_dir_all` 144-151 ms, `rm -rf` 147-175 ms. The walk unlinks by full path (walkdir) where the other two use `unlinkat` on an open folder, about 15% slower, the price of progress and cancel between entries.

## Memory and start of the real window

The release binary (`rdebug` profile, same optimisation) under Xvfb with `ZELAZO_RENDERER=cpu`, the 100k folder of the tables above. `tmp/scripts/startup_bench.py` (not in the repo) starts the program, polls its control socket until `presented_frames` is 1 and reads `/proc/<pid>/status` 3 s later; the refresh rows press F5 through the control socket every 1.5 s. RSS does not depend on the machine's load; the start times were taken under a load average of 7 to 9, so only the best of 7 runs means anything.

| | before | after |
|---|---|---|
| first frame, small folder (best / median of 7) | 34 / 53 ms | 25 / 40 ms |
| first frame, 100k folder (the first 2000 entries) | 24 / 32 ms | 20 / 59 ms |
| RSS, small folder | 39 MB | 39 MB |
| anonymous RSS, 100k folder, 3 s after start | 100 MB | 38 MB |
| anonymous RSS after 10 refreshes of the 100k folder | 705 MB | 63 MB |

What changed:

- zelazo kept every message in the replayable log for good, also in a window: each listing (an `Arc` of 100k entries) and each streamed chunk stayed alive, and since the log held a clone of the message, `Arc::unwrap_or_clone` in `FileManager::listed` deep-copied the listing every time. A window now keeps the log only with a control socket or `ZELAZO_MESSAGE_LOG=1` (the refresh rows run with `ZELAZO_MESSAGE_LOG=0`, since they use the socket).
- glibc keeps memory freed on another thread than the one that allocated it in that thread's arena (the listing is built on rayon and task threads and dropped on the window's thread); `MALLOC_ARENA_MAX=1` showed it (89 MB after 10 refreshes). The zelazo window calls `malloc_trim(0)` when it goes idle after an update: 0.1-0.5 ms, about 4 ms after a big free.
- The listing allocates each path with its exact size (`PathBuf::push` doubled the buffer) and the streamed listing reserves its whole length once instead of doubling: `list_sync` of 100k files +40 MB -> +36.5 MB (core `perf` test, A/B three runs each).

Not compared with Nemo, Nautilus or cosmic-files: none is installed in the container (installing one needs a change of its Dockerfile).

## Ideas not done yet

- Measure the chunked listing on a real network file system.
- Move `Selection` / `order` rebuilds off the UI thread above ~500k entries (sort of 100k takes 12 ms with `par_sort_by`, so it only matters far beyond that).
- `imagia::Batch` to cap the decode threads of the thumbnail jobs when the window and other work compete for cores.
