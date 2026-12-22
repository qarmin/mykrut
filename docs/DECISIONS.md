# Decisions

## Goals

- A fast, modern file manager for Linux, built with zelazo (UI) and imagia (images). Heavily inspired by Nemo; written to avoid its crashes and slow icon handling.

## Design

- Linux only: the app uses udisks, MTP and inotify, and no Windows or macOS support is planned.
- No automatic folder watching by default, to stay lean in directories with thousands of files; an opt-in inotify watcher is in the settings dialog.
- Thumbnails are loaded asynchronously by imagia under a memory budget, so a folder with 100k files does not block the UI (numbers in `docs/PERFORMANCE.md`).
- Devices are managed through `lsblk` and `udisksctl`.
- Opening an executable text file (shebang plus the executable bit) asks before running it, like Nautilus and Nemo, because a double click on a downloaded script should not run it unseen; binaries still run directly, and a setting can make scripts always run or always open as text. Tests never start a process: `spawn` records the launches (`spawn::LAUNCHED`) under `cfg(test)`.
- The settings dialog has tabs (Appearance, Views, Behavior) with a fixed page height, so new settings do not grow the dialog past a 700 px window.
- User scripts live in `~/.local/share/mykrut/scripts` and get the selection as arguments plus the `NAUTILUS_SCRIPT_*` and `NEMO_SCRIPT_*` variables, so existing Nautilus and Nemo scripts can be linked in unchanged; a separate folder keeps mykrut from running scripts written for another file manager without being asked.
- File icons come from the bundled SVG set by default (identical on every desktop, no disk access); the "System" style reads the desktop's icon theme (`crates/core/src/icon_theme.rs`, the theme from GTK/KDE settings files or `gsettings`, Adwaita when none is set). Each theme is indexed once (a directory listing per theme folder, about 20 ms for Adwaita + hicolor) so a lookup touches no disk. An SVG file wins over a PNG at the same size distance (drawn at any size by zelazo-svg); a PNG-only icon is taken at the size closest to 64 px and scaled by the renderer.
- A new window is a new process (`spawn::open_window`): the model holds one window's tabs, selection and dialogs, and splitting it into per-window state for zelazo's `App::windows` is a large refactor. Settings and bookmarks are shared through their files and copy/paste through the system clipboard. TODO decision: in-process windows (needed for dragging files between windows and a shared transfer panel).
- Menu actions use Nemo's `.nemo_action` format instead of a format of mykrut's own, so the actions users already have work; Nemo's folders are read as well as `~/.local/share/mykrut/actions`. `Conditions` (desktop, dbus, gsettings, exec checks) are not evaluated and hide the action rather than show it where it does not belong. Mock mode and tests read only the user folders of the sandbox.
- Own shortcuts are a `[shortcuts]` table in `shortcuts.toml` beside the settings, chord text (zelazo `KeyChord`) to a menu bar command name; they are checked before the fixed keys of `nav.rs` instead of replacing that table, so the built-in keys need no description as data and a broken file only loses the own bindings.
- Applying a folder's permissions to its content gives folders the chosen bits and files only the read and write bits, keeping each file's own execute bits (like `chmod -R a=rwX`), so a folder made browsable does not turn every document into a program; symbolic links are skipped and mounted file systems inside are not entered.
- The Owner and Group list columns sort by uid and gid, not by name: a name lookup per comparison would slow sorting big folders, and one folder rarely has several owners.
- Starred files are a list of paths in `starred.toml` beside the bookmarks, not gvfs metadata (Nemo) or localsearch (Nautilus): no daemon needed and it works on any file system; stars follow renames and moves done in mykrut (and their undo), not those done elsewhere, and a non-UTF-8 path cannot be starred (TOML strings).
- mykrut draws its own title bar and borders (zelazo `window_frame`) where the desktop draws none (GNOME Wayland), instead of winit's Adwaita frame, so no tiny-skia stays in the tree and the frame follows mykrut's theme.
- `--mock` (`MYKRUT_MOCK=1`, `just mock`) runs on generated sample data and touches no real files, so destructive operations can be tried safely.
- zelazo and imagia are path dependencies on the local checkouts next to this repo, so mykrut can drive changes in both libraries without waiting for a push or a release; problems found in them are collected in `docs/EXTERNAL_DEPS.md`.
- imagia is the only image library (decoding, thumbnails, EXIF) and zelazo-svg (through imagia) the only SVG one. One image crate stays in the tree transitively: `tiny-skia` comes with winit's Adwaita title bar on GNOME Wayland (zelazo's `wayland-csd` feature), until mykrut draws zelazo's own window frame. hayro is patched in `vendor/hayro` onto zelazo's vello_cpu 0.5 without `png` and onto imagia for resampling, and hayro-syntax in `vendor/hayro-syntax` onto imagia for JPEG streams instead of zune-jpeg (docs/EXTERNAL_DEPS.md).
