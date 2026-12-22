# TODO

Only open work. Remove an item when it is done. The previous Slint implementation is in git history (commit `5d99965`), use it as the reference for behavior.

## Foundation and build

- `justfile`: check that `run`, `runr`, `binaries` and the `*-sys` check still make sense without Slint; decide on cargo-zigbuild with the wgpu/glow stack.
- CI: zelazo and imagia are path dependencies on sibling checkouts, so a CI build must clone both next to mykrut (or switch back to git dependencies once the needed changes are pushed).
- `--film` (zelazo films from a TOML script) is rejected with `FilmUnsupported`: `cli::film_plain` needs a `Fn() -> Harness` that can be called from several threads, while `headless` builds a mock sandbox and returns a `Result`.
- Window size is restored at start (`prepare` closure of `run_app` sets the harness size) and saved by a 2 s timer from the size the view saw; the maximized state is restored (`WindowOptions::maximized` and `maximized_report` in zelazo); missing: window position (no winit event is wired, Wayland gives none anyway).

## UI components (port from the old `.slint` files)

- Gallery: cells keep a fixed width and share the free width of a line as gaps (`slot_width`), clicks in the gaps go to the background like in Nemo; Ctrl+wheel and the touchpad pinch resize the items (`on_pinch` on the pane, `Msg::ZoomBy`); Ctrl+0 resets the size; the list view zooms its row height the same way (`row_px`).
- Split view: the window toolbar and sidebar act on the active pane (each pane has its own back/forward/up and breadcrumbs); each pane bar has its own view-mode toggle and folds a long path into `...` plus the last 3 folders (8 in the window toolbar); the number of crumbs follows the real width of the strip from the previous frame (`crumbs_that_fit`, an estimate from the character count since there is no text measuring in the view).
- Quick preview: Space opens an image (up to 1280 px) or the head of a text file for the selected/cursor file (src/preview.rs, Escape or Space closes); arrow keys step to the previous or next file (folders skipped); the first page of a PDF is rendered through hayro (`render_pdf_page`); a video shows a frame a second in (`video_frame`, needs `ffmpeg` in PATH).
- Context menus (copy, cut, paste, rename, trash, delete permanently, restore in the trash, open with, compress exist);; "Copy path" uses the text clipboard, "Open in new tabs" opens every selected folder, the trash entry of the sidebar has "Empty trash" on right click.
- Sidebar folder tree (side_tree.rs): a right-clicked row is not highlighted while its menu is open; the drop targets over the rows follow the scroll of the last frame (a wheel turned during a drag lags one frame); an unlisted folder always shows an expander until it is opened; the listing of an expanded folder is refreshed only when the active folder is that folder and reloads.
- Starred files (starred.rs): stars do not follow renames or moves made outside mykrut (a starred path that disappeared is just not listed); no star column like Nautilus.
- Sort by Size keeps folders in name order; Nautilus orders them by their item count (dir_counts.rs has the counts, but they arrive after the listing, so the order would shift while counting).

- Translation (i18n.rs, app/i18n/pl.toml): most texts go through `tr` / `trf` / `trn` (plural forms); still English are error and status messages built with `format!` in operations (archive, devices, udisks, remote, open with, make link, folder with selection, chmod results), media metadata labels, the drag ghost tooltip, sizes (KB, MB) and dates; no other language than Polish.

## File operations (glue to port off Slint)

- System clipboard: files go through `Task::copy_files_to_clipboard`; missing: a cut flag (`x-special/gnome-copied-files` with `cut`) so a cut in mykrut moves when pasted in another file manager (the clipboard crate in zelazo sets only the URI list; a workaround through `xclip` or `wl-copy` needs those binaries, none is installed here).
- Undo/redo of permanent delete (not undoable by design); undo of trash restores by original path and is untested against the real trash.
- Drag and drop: dragging an already selected row (list or grid) onto the other pane moves it there (same device) or copies it (`Msg::DragEnd`, band.rs; an unselected row still starts the rubber band); dropping on a folder row moves it inside; tabs can be reordered by dragging them (`Msg::MoveTab`); a folder row under dragged files gets an accent border (`Msg::DropOver`, from `on_hover`); a label with the item count follows the pointer, over the sidebar and the other pane too (`band::ghost` on `Layer::Drag`, which is not clipped); files dropped on a tab label go to that tab's folder (`Msg::TabHover`); folders and tab labels spring open under resting files (spring.rs; in split view the pane of a switched tab has no stable slot yet, so a drop after a tab switch there is lost); missing: dragging out to other applications (zelazo has no drag source; dropping files in from other applications works).

- Copying onto FAT/exFAT: a name the file system refuses (EINVAL on create) is reported as `FileOpError::NameNotAllowed` (copy_progress/run_state.rs `creation_error`); untested on a real FAT mount (no loop mount in the container).

## Devices and remote

- UDisks2 is used over zbus (src/udisks.rs, signal watcher, no polling; tested against a fake service on a private dbus-daemon). "Mount disk image" in the context menu of .iso/.img attaches a read-only loop device and mounts it (`udisks::mount_image`, tested against the fake service only). Encrypted (LUKS) volumes of removable drives show as locked and ask for the passphrase (`udisks::unlock_and_mount`, fake service only; internal encrypted partitions are hidden by the system hint, no re-lock). Missing: a real-hardware check of eject vs power-off (only the fake service is tested), watching the gvfs directory works only if it exists at startup.
- MTP: phones already mounted by gvfs show up in the Devices section and are browsed through the FUSE folder (no `mtp-rs`; mounting an unmounted phone is left to the desktop or `gio mount mtp://...`); detect unmounted MTP devices over USB and mount them from the sidebar (needs a real phone to test).
- Remote locations: ssh/sftp/smb/ftp/dav URIs typed in the location bar or in the "Connect to server..." dialog mount through `gio` (src/remote.rs); successful ones are remembered without the password (src/servers.rs, sidebar "Servers", right-click opens a dialog to rename or forget). Ssh/sftp servers and the connect entry use a server icon, other schemes a globe (`servers::scheme_icon`). The sidebar entry "Network" runs `avahi-browse -a -t -p -r` and lists smb, sftp, ftp, dav and nfs services (src/network.rs, parser tested on sample output; avahi-utils is not installed here, so a real scan is untested).

## Thumbnails and images (imagia)

- PDF (hayro, tested with a generated PDF) and audio cover (lofty, tested with a generated mp3 carrying a PNG cover and without a cover) thumbnails write through imagia; missing: a test with ffmpegthumbnailer (external binary).
- `imagia::Batch` was considered for the thumbnail jobs and not used: the in-flight cap in `thumbs.rs` already bounds threads and Batch would delay per-item results until a whole batch is done.
- Camera RAW: imagia's `raw` feature is enabled (release build +0.7 MB, 38.9 -> 39.6 MB, +1 min compile) and RAW extensions are classified as images; missing: a test with a real RAW file (none available here), HEIC/AVIF (`avif` feature: measure first).

## Watching and performance

- Chunked listing: the first 2000 entries of a bigger folder are shown, then chunks of 10000 are appended while the rest is read (`LocalFs::list_streaming`, `Msg::ListedChunk`), the final result replaces them (it carries the sniffed MIME types); the status bar shows the count so far; missing: measuring on a real slow network folder.
- UI stall watchdog equivalent (frame time overlay is available with F12 in zelazo).

## Testing and tooling

- Golden trees of every screen are tested (`app/tests/golden/*.tree`, refresh with `UPDATE_GOLDEN=1` after looking at the PNG); pixel goldens are not kept in git (fonts differ). `--explore` and `--screen` for the window (`--gui`) are not wired, `--screen` renders headless only.
- `explorer_many_seeds` (ignored, `EXPLORE_SEED=n` runs one seed) is the long exploration variant; `EXPLORE_FROM` and `EXPLORE_TO` give a range (the default 126..170 passes); `--screen` runs inside the explorer jail only in tests, per-screen explorer seeds beyond 4 screens are not run.

## Mock mode

- `--mock` / `just run-mock` is a throwaway sandbox on the real filesystem under the temp dir (app/src/mock.rs), not an in-memory VFS: HOME and XDG dirs point into it, navigation outside is refused, opener/launch/gio/udisks/system clipboard are disabled, and it is deleted on exit. `--latency` and `--fail-rate` inject delay and failure into listings and file operations (mock_chaos.rs). Missing: an in-memory backend seam (service trait), `--scenario` replay, fake devices are only listed (opening one is refused), harness (in-process) tests in mock mode (only the binary tests in app/tests/mock_mode.rs exist because enter() sets env vars).
