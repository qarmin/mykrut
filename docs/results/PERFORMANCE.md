# Performance

Measurements of the zelazo based UI, taken with the in-tree benchmarks in `app/src/perf.rs` (ignored tests, release profile, headless harness with the CPU rasteriser, 24 core desktop, warm dentry cache). Reproduce with:

```
seq 1 100000 | sed 's/^/file_/; s/$/.txt/' | (mkdir -p tmp/perf_dir && cd tmp/perf_dir && xargs touch)
cargo test --release -p mykrut large_directory -- --ignored --nocapture
cargo test --release -p mykrut thumbnail_throughput -- --ignored --nocapture
```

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

## Frame cost

A frame after a scroll step is 2.7 ms (layout diff + scene + CPU raster of the damaged area) with the whole 100k listing loaded. The GPU path was not measured here (the harness rasterises on the CPU); F12 in the real window shows the same numbers with the GPU stages.

## Re-measured on zelazo `fxes` (umbrella crate)

Same machine, release profile: `list_sync` 57.6 ms (a first run with a cold cache gave 192 ms), first frame 6.3 ms, scroll frame 3.2 ms, grid scroll frame 4.5 ms, split scroll frame 3.5 ms; thumbnails 141 / 564 / 1474 per second on 1 / 4 / all threads, cache hit 23 us. All within noise of the numbers above (the grid scroll frame is about 0.3 ms slower than before, the list frames are the same); no regression to fix.

After chunked listing appends, drag and drop handlers on every row and cell, and the per-pane toolbar (100k files): `list_sync` 56.6 ms, first frame 5.4 ms, scroll frame 3.1 ms, grid scroll frame 4.5 ms, split scroll frame 4.0 ms (was 3.5-3.6, one `cx.size` lookup per visible row for the drop handler); no regression worth fixing.

## Ideas not done yet

- Append the listing in several chunks (today: the first 2000 entries, then the complete listing replaces them) and measure on a real network filesystem.
- Move `Selection` / `order` rebuilds off the UI thread above ~500k entries (sort of 100k takes 12 ms with `par_sort_by`, so it only matters far beyond that).
- `imagia::Batch` to cap the decode threads of the thumbnail jobs when the window and other work compete for cores.
