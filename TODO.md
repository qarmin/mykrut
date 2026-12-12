# TODO

Only open work. Remove an item when it is done. The previous Slint implementation is in git history (commit `5d99965`), use it as the reference for behavior.

## Foundation and build

- Drop the remaining `app/assets/icons` dead weight once icons are wired in (see Icons), or load them through zelazo's SVG support.
- `justfile`: check that `run`, `runr`, `binaries` and the `*-sys` check still make sense without Slint; decide on cargo-zigbuild with the wgpu/glow stack.
- CI: build with the new git dependencies (zelazo, imagia from crates.io); consider a `cargo update -p zelazo-app` recipe for tracking `master`.
- Decide on `rust-version` (imagia needs 1.99) and clean unused workspace lints/deps.
- Remove `#[allow]`s for dead code in `bookmarks.rs` and `format_util.rs` once used.
- Settings: `settings.rs` is kept but only `show_hidden` and sort are wired; wire window size, item size, icon style, thumbnail size and memory budget.

## UI components (port from the old `.slint` files)

- Icons: SVG icons per file type and for the toolbar (monochrome and colored sets), using `icon_map` from core.
- Breadcrumbs instead of the plain path field (keep the field for editing).
- Places sidebar sections: Computer / Places / Devices / Bookmarks, with disk-usage bars.
- Grid (gallery) view with thumbnails and the item size scrubber, Ctrl+wheel zoom.
- List view: resizable and toggleable columns, rubber-band selection, keyboard navigation (arrows, Home/End, type-to-find), reveal of the selected row.
- Tab strip with per-tab history.
- Two-pane split view with a resizable divider.
- Search bar and results view.
- Settings popup (theme dark/light, icon style, thumbnail size, auto refresh, hidden files).
- Properties dialog (permissions, owner, deep directory size, media info, EXIF).
- Bulk rename dialog with template patterns (`crates/core/src/bulk_rename.rs`).
- Progress dialog for copy/move with pause, cancel and conflict resolution.
- Trash bar (restore, empty trash) and the `trash:///` location.
- Root-mode warning banner and title suffix.
- Folder (background) context menu with paste, new file, properties; full file context menu (open with, copy, cut, compress, properties).
- Status bar: item count, selection size, free disk space.

## File operations (glue to port off Slint)

- Copy / cut / paste with the progress engine from `crates/core/src/copy_progress.rs`.
- System clipboard integration for file lists (copy paths between apps).
- Undo/redo for rename, create, trash, copy, move.
- Drag and drop: internal between panes/tabs and from/to other applications (`Element::on_files`).
- Archives: compress and extract (zip, tar, gz, xz, bz2, 7z, rar).
- Open with: default application lookup, "open with" list, bulk-open confirmation.
- Permanent delete with confirmation, create file, symlink handling.

## Devices and remote

- UDisks2 mounting through zbus (the dependency was removed; re-add when porting).
- MTP device detection and browsing (`mtp-rs`).
- Remote locations (sftp/smb) from the old `remote.rs`.
- Mount/unmount events refreshing the sidebar.

## Thumbnails and images (imagia)

- Async thumbnail loading in the new UI: `generate_or_fail` on a worker pool, results into zelazo `SharedAssets`, memory budget (`thumb_mem_budget_mb`).
- Replace `kamadak-exif` with imagia's `metadata`/`inspect` for the properties dialog, if it covers all the shown tags.
- PDF (hayro), audio cover (lofty) and video (ffmpegthumbnailer) thumbnails already write through imagia; add tests with real files.
- Use `imagia::Batch` to cap the total threads used by thumbnail generation.
- Camera RAW and HEIC/AVIF previews: enable the `raw` feature and measure compile time and binary size.

## Watching and performance

- Optional (experimental) folder watcher with `notify`, as before (off by default).
- Large directories: sorting and listing off the UI thread, incremental listing of 100k+ entries.
- UI stall watchdog equivalent (frame time overlay is available with F12 in zelazo).
- Benchmark startup and listing against the Slint version.

## Testing and tooling

- Screens registry (`--screen`, `--png`, `--tree`) as in the zelazo examples, plus golden screenshots.
- Harness tests for every dialog and the context menus; `Harness::explore` and pose sweep runs.
- Control protocol flags (`--stdio`, `--control`) for driving the app from agents.

## Docs

- README: screenshot, build instructions for the new stack, feature list vs. what is done.
- CLAUDE.md with the zelazo workflow and the rules used in this repo.
