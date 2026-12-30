# mykrut

A fast, modern file manager for Linux, built with Rust and [zelazo](https://github.com/qarmin/zelazo) (images via [imagia](https://github.com/qarmin/imagia)).

The design was heavily inspired by [Nemo](https://github.com/linuxmint/nemo), which covered almost all my needs perfectly. The main pain points that led me to write my own: occasional crashes, icon flickering on mixed-DPI setups with multiple monitors, and very slow thumbnail rendering when browsing directories with thousands of images.

> **Linux only.** The app uses udisks, MTP and inotify - no Windows/macOS support is planned.

<div align="center"><img src="https://github.com/user-attachments/assets/36fe3429-0eb1-4375-a55c-f47ae69343eb" alt="screenshoot" width="800" /></div>

<div align="center"><img src="docs/screenshot.png" alt="zelazo rewrite" width="800" /></div>

## Features

Implemented in the zelazo rewrite (see `docs/TODO.md` for what is still missing):

- Tabs with per-tab history, and a two-pane split view (F3) with a draggable divider; Shift+F5 / Shift+F6 copy or move the selection into the other pane
- List view (toggleable columns) and grid view with asynchronous imagia thumbnails under a memory budget
- Places sidebar with bookmarks and a devices section (UDisks2 and gvfs, usage strips, mount, unmount, eject)
- Copy, cut, paste running side by side in a progress panel (speed, time left, pause, cancel) with conflict resolution, trash view with restore, permanent delete, rename, new file/folder, bulk rename with template patterns, undo/redo
- Archives - extract here, compress to zip/7z/tar
- Recursive search by name or contents with type, date and size filters, recently used files, select by pattern, properties (with deep directory size counting), open with (installed applications, default application)
- New documents from `~/Templates`, user scripts from `~/.local/share/mykrut/scripts` (Nautilus and Nemo scripts work), Nemo actions (`.nemo_action` files), Tab completion in the location field
- Rubber band and file drags scroll the pane at its edge; files dropped from other applications are copied into the current folder
- Four styles (standard, Mint-like green, neon, high contrast), each dark and light, keyboard navigation with type-to-find
- A file chooser for scripts and program-running portal backends: `mykrut --choose file|files|folder|save [--save-name NAME] [--choose-filter "*.png; *.jpg"]` prints the chosen paths on stdout, one per line, and exits with an error when cancelled
- Shown folders follow changes made elsewhere (inotify; a big folder reloads at most every 2 s, without flashing a partial listing), switchable in the settings

Performance numbers (100k file folder, thumbnails) are in `docs/results/PERFORMANCE.md`; notes on external dependencies (mainly zelazo and imagia) from this port are in `docs/EXTERNAL_DEPS.md`.

## Build & run

```bash
# needs a recent stable Rust (imagia requires 1.99) and the zelazo and imagia checkouts next to this repository (../zelazo, ../imagia)
cargo build --release
# binary: target/release/mykrut
```

Or with `just`:

```bash
just run     # debug
just runr    # release
just mock    # safe sandbox on generated sample data, touches no real files (also: --mock, MYKRUT_MOCK=1; just mockr for release)
just run-mock-huge 50000    # mock plus a bookmarked folder of 50000 valid images (Pictures/huge_images), made once in tmp/mock/huge-images
```

### Release binaries (Linux, portable)

Requires [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild) and a Rust target:

```bash
cargo install cargo-zigbuild
rustup target add x86_64-unknown-linux-gnu
just binaries   # output: binaries/linux_mykrut
```

`mykrut [PATH...]` opens folders in tabs and selects files in their folder (`file://` URIs work too); `--select` selects folders as well and `--properties` shows the properties of the paths.

To get mykrut into the application menu with its icon, install the binary (`cargo install --path app`) and run `just install-desktop` (desktop entry and icon under `~/.local/share`). `just install-show-in-folder` makes it answer "Show in folder" of browsers and other programs even when it is not running.

## License

MIT - see [LICENSE](LICENSE)

---

> **Note:** this project was developed with AI assistance (Claude Code).

## Documentation

- [`docs/COMPARISONS.md`](docs/COMPARISONS.md)
- [`docs/DECISIONS.md`](docs/DECISIONS.md)
- [`docs/FILMS.md`](docs/FILMS.md) short films that present the application (`just films`)
