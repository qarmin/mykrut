# TODO

Only open work. Remove an item when it is done. The previous Slint implementation is in git history (commit `5d99965`), use it as the reference for behavior.

## Foundation and build

- `justfile`: check that `run`, `runr`, `binaries` and the `*-sys` check still make sense without Slint; decide on cargo-zigbuild with the wgpu/glow stack.
- CI: build with the new git dependencies (zelazo, imagia from crates.io); consider a `cargo update -p zelazo-app` recipe for tracking `master`.
- Settings: `window_size` is not wired: zelazo WindowOptions has no initial size and no resize event.

## UI components (port from the old `.slint` files)

- Grid view: Ctrl+wheel zoom (zelazo has no wheel-with-modifier event; the item size slider is in Settings and Ctrl+plus/minus work), persisted per-tab mode.

- List view: rubber-band selection.
- Split view: the sidebar and toolbar act on the active pane only (no per-pane toolbar or breadcrumbs).
- Context menus (copy, cut, paste, rename, trash, open with, compress exist).

## File operations (glue to port off Slint)

- System clipboard: file lists are copied as `file://` URIs text; add the `x-special/gnome-copied-files` / `text/uri-list` MIME once zelazo exposes non-text clipboard.
- Undo/redo of permanent delete (not undoable by design); undo of trash restores by original path and is untested against the real trash.
- Drag and drop: internal between panes/tabs and out to other applications (dropping files in from other applications works).

## Devices and remote

- Devices currently come from `lsblk` polled every 3 s and `udisksctl mount/unmount` (src/devices.rs); replace with zbus UDisks2 signals (no polling, no external binaries) and add "Computer" section with internal disks.
- MTP: phones already mounted by gvfs show up in the Devices section and are browsed through the FUSE folder (no `mtp-rs`; mounting an unmounted phone is left to the desktop or `gio mount mtp://...`); detect unmounted MTP devices over USB and mount them from the sidebar.
- Remote locations: ssh/sftp/smb/ftp/dav URIs typed in the location bar mount through `gio` (src/remote.rs); missing: a "Connect to server" entry in the sidebar and remembered servers.

## Thumbnails and images (imagia)

- PDF (hayro), audio cover (lofty) and video (ffmpegthumbnailer) thumbnails already write through imagia; add tests with real files.
- `imagia::Batch` was considered for the thumbnail jobs and not used: the in-flight cap in `thumbs.rs` already bounds threads and Batch would delay per-item results until a whole batch is done.
- Camera RAW and HEIC/AVIF previews: enable the `raw` feature and measure compile time and binary size.

## Watching and performance

- Incremental (chunked) listing of 100k+ entries and of slow network filesystems; see `docs/PERFORMANCE.md`.
- UI stall watchdog equivalent (frame time overlay is available with F12 in zelazo).

## Testing and tooling

- Screens registry (named states for `--screen`, as in the zelazo examples) and golden screenshots; `--png`, `--tree`, `--stdio`, `--mcp`, `--control` exist (src/cli.rs) but `--explore` does not.
- Pose sweep runs (dialogs and context menus are covered by sweep tests in tests_edge.rs). (`Harness::explore` runs in `tests_explore.rs` inside a navigation jail; `explorer_many_seeds` is the long ignored variant.)

## Mock mode

- `--mock` / `just mock` is implemented as a throwaway sandbox on the real filesystem under the temp dir (app/src/mock.rs), not a pure in-memory VFS: HOME and XDG dirs point into it, navigation outside is refused, opener/launch/gio/udisks/system clipboard are disabled, and it is deleted on exit. Fake bookmarks are seeded. Missing: an in-memory backend seam, fake devices are only listed (opening one is refused), harness (in-process) tests in mock mode (only the binary test app/tests/mock_mode.rs exists because enter() sets env vars).
