# External dependencies: only what is still not fixed

State of the local zelazo checkout (branch `update`) and the local imagia checkout (0.3.0), both path dependencies. Things that were fixed (node hover only from the wheel, `Harness::wait_until`, `assert_no_visual_change`, Alt/Meta in `Modifiers`, `Button::align`, `dialog_with_width`, the umbrella crate `zelazo`) were removed from here. This file is a living list: when something is fixed, its entry disappears. zelazo and imagia come first (they are the author's own), then the other dependencies with workarounds, because a fix there takes a long way. Raw notes: `tmp/ZELAZO_NOTES.md`.

## zelazo

### Priorities

1. **`virtual_grid` widens its cells to share the row**, while a file manager wants fixed-width cells (the item size) with a column count from the width. mykrut keeps a `virtual_list` of rows of cells and uses `VirtualList::of_items` (made public on the zelazo branch `mykrut-support`) for `on_visible`; arrow keys, scrolling and the rubber band are still computed by hand. A `fixed_cell_width` mode of `virtual_grid` would remove that.
5. **Dragging files out of the window.** There is no drag source outside the window (only `on_files` from outside). The file clipboard (`Task::copy_files_to_clipboard`) is used, but it has no cut/copy flag, so a cut is remembered inside the application only.
6. **A table for a file manager**: `table` has no icons in cells, no multi-row selection, no custom virtualised rows and no real column resize event. Built by hand from `virtual_list` plus a custom header (sorting with an arrow, a resize handle).
7. **`tabs` as a "bar only" variant with a close button and icons.** The widget wraps the content in a panel with padding; a custom bar (`Role::Tab`) was written.
8. **Internal drag and drop on the target side.** `on_drag` plus `on_drop` on the source node are enough to move selected rows to the other pane or a folder (`Msg::DragEnd`), but there are no target events carrying a payload (enter, leave, drop), so positions are computed from geometry (`Drop` has x/y relative to the source node). `on_hover` does fire on other nodes while a drag is in progress (since the harness fix in zelazo, `drag_to` moved the pointer after telling hover), which is what marks the folder under the dragged files. There is no drag ghost. `on_drop` without `on_drag` on the same node never receives the event (an empty `on_drag` must be added), and the documentation says nothing about it.
9. **Drag events for a selection band.** `Drag` carries no modifiers (Ctrl must be remembered from `on_pointer_down`), there is no `on_drag_start` / `on_drag_end` with a position; the start point comes out as `(x - dx, y - dy)` from the first `Drag`, and in the harness `press_down(Selector::Point)` does not set the previous pointer position (a test must move the pointer first). There is no ready `selection_band` widget.
10. **`E-RENDER-003` after a rounded clip (fixed in zelazo, `mykrut-support`).** A repaint of a region cutting a rounded clip (a pill shaped progress bar inside the sidebar) gave other pixels than a full render, because the round cut was measured only over the repainted area and the rasterizer bends a curve at the edge of its mask. Fixed by measuring it over the whole box (`cut_round`); `explorer_many_seeds` 126..170 now passes. Pitfall otherwise: the failure showed only after other seeds had run, because the long run reaches the state through earlier seeds (seed 128 alone reproduces it).
11. **Fonts.** The built-in ones have no CJK or emoji; a test with `日本語.txt` gives `MissingGlyph` and empty rectangles, and in a real window the fallback works only when the user has such system fonts. Visible at once for a file manager. An explicit fallback (fontconfig) or an optional small Noto bundle would help. In addition `ICU4X data error: No segmentation model for complex script: Chinese/Japanese` is printed to stdout or stderr on every render of such a name: it should go through `log` and at most once per process.

### Other widget and window gaps

- **Positions of pointer events are relative to the node** (`PointerPress` x, y), so a menu that opens at the click as a child of the root needs the window position (`window_x`, `window_y`, added in zelazo); using x, y opened menus in a wrong place.
- **Text wraps by default**, also in a cell of a fixed-height row (a 200-character file name makes a 120 px cell in a 28 px row). Every single-line cell must be marked explicitly with `text_overflow(Ellipsis)`. A saner default would be `Clip` / `Ellipsis` in a fixed-height container, or a warning with a hint. Similarly a button label does not shorten when space is missing (after narrowing a column with the handle the header label went outside its box, `W-LAYOUT-003`; `overflow_x: Clip` and `Ellipsis` had to be added by hand).
- **No clipping of text to N lines**; names in the grid are single-line with an ellipsis (in the old application they were two-line).
- **The default highlight of a selected `ListItem` in the dark theme** (`surface-selected`) was almost invisible, so `color::SELECTION` had to be given explicitly. Not rechecked on `fxes`.
- **Keys are global in the window.** Two panes with the same list forced `t{n}-` prefixes in every row and cell key. An `Element::scope(prefix)` (automatic prefixing of descendants) would help.
- **`split_view` has no minimum size derived from the content**: a too narrow pane gives overflow diagnostics, `MIN_PANE` was chosen by hand and `Overflow::Clip` added.
- **No window position and maximise events** (the window title is set with `Task::set_title`).
- **`insert_child`**: a conditional bar (search) forced building the root's children from a list; `with_children(Option<Element>)` works because `Option` is an `IntoIterator`, but one has to think of it.
- **Layout shortcuts**: a simple "stretch and clip" needed a custom `fill()` helper (grow=1, basis=0, min_size=0). Missing: `.grow()`, `.width(px)`, `.padding(x)` on `Element` and `Element::text(..).ellipsis()`; `LayoutStyle`, `Edges` and `Size<Dimension>` are verbose.
- **Ctrl+plus**: `Key::Char('+')` needs a manual match of `'='` as well.
- **`on_scroll` on a node of a wrong role** (e.g. `Group`) gives `EventNotSupportedByRole`, which is an error in tests; the message does not say which roles are allowed (`role_accepts` is in the API, worth mentioning in the hint).
- **`cx.size(key)` returns `None` until the first frame with a layout**; in tests call `h.rect(..)` first, otherwise size-dependent values (e.g. saving the window size) are empty.

### Harness and testing

- **`sweep_poses` with the `Pressed` pose changes the application state**: after a sweep the `breadcrumbs` node disappeared, because pressing a path navigates and is not undone (the documentation says "taking each pose back"). mykrut sweeps only `Hovered` and `Focused`.
- **The explorer presses Delete and Backspace on focused nodes**, so an application on real files needs a "jail" (here `cfg(test)` in `Tab::navigate`); `Element::destructive` does not cover shortcuts on the root. This pattern should be described in the explorer documentation.
- **Timers in the harness**: `Task::timer` and `after` do not fire in `settle()`, `h.advance(ms)` is needed; worth adding to the GUIDE next to the description of `settle`.
- **`press_down(Selector::Point)` does not set the previous pointer position** (see item 9), so the first `drag_to` has `dx = dy = 0`.
- **Logging pitfall**: `tracing_subscriber::fmt` writes to stdout by default, which breaks the JSON-RPC protocol; `with_writer(stderr)` is needed. Worth adding to the GUIDE (BEST_PRACTICES has it, the GUIDE does not).
- **Wayland and the process environment**: the winit message when the socket is missing ("os error at .../wayland/event_loop/mod.rs:89: Could not find wayland compositor") does not say that it looks in `XDG_RUNTIME_DIR` / `WAYLAND_DISPLAY`. `weston --backend=headless --socket=wl-test` was enough to reproduce; worth describing in the window test documentation (now only Xvfb).

### docs/BEST_PRACTICES.md of zelazo: what is missing or imprecise

- **The "mock behind a trait" pattern assumes services that return a `Snapshot`.** A file manager has the disk as a service, but an in-memory mock would mean a custom VFS; a temporary sandbox on a real file system with redirected HOME and XDG is more sensible (done in mykrut). Worth adding this variant as an alternative together with the needed safeguards (refusing navigation outside the sandbox, a binary test that the real HOME was not touched, leaving `XDG_RUNTIME_DIR` alone).
- **A delay "on the application clock" (`Task::after`) does not fit work in a worker thread**: listing is a `Task::run` on a thread, so the delay is a `thread::sleep` in the mock. For applications with worker threads it is the only way; worth saying so explicitly (and that harness tests should not set the delay globally).
- **Transient states (loading, copy progress) are hard to show on screen without a race.** The solution in mykrut: an explicit `Msg::Preview(..)`. Worth describing this pattern, or giving `Harness` a way to hold `Task::run` until `release()`.
- Missing: how to make `--screen` in a window (`--gui`) instead of without one; how to combine `cli::Common` with own options (here own options are parsed before `common.take`); that `just lint` with `-D warnings` does not cover integration tests without `--all-targets`.
- Inaccuracy: section 2 mentions `cargo upgrade --incompatible allow`, while the example assumes `path = "../zelazo/..."`, which works for an application outside the repository only together with `[patch.crates-io] imagia = { path = "../imagia" }`: zelazo's crates ask for imagia from crates.io, and without the patch they get the published release, which lacks the API they use (`ops::orient_u8`), so `zelazo-video` fails to compile.

## imagia

- No convenient `Image` constructor from a ready RGBA buffer with a stride; for zelazo `zelazo-scene` had to be added just for `Rgba8Image`.
- No API "thumbnail to a size in memory and on disk in one call": `generate_or_fail` writes a PNG into the freedesktop cache and then it is decoded a second time into memory.
- `imagia::Batch` was considered for thumbnail jobs and not used: the limit of jobs in flight in `thumbs.rs` already bounds the threads, and `Batch` would delay the results of single items. A variant returning results as a stream would be more convenient.
- The `raw` feature is on: +0.7 MB (38.9 to 39.6 MB), +1 minute of compile time. The release size of 37-40 MB is mostly wgpu, the imagia decoders and hayro. mykrut lists the imagia codecs one by one instead of `common`, which would also build the vendored rav1e AVIF encoder (`avif-encode`) that a file manager never uses.

## Other dependencies (with workarounds)

- **winit / sctk-adwaita (through zelazo-shell).** On every start on Wayland `WARN sctk_adwaita::buttons: Ignoring unknown button type:` (an empty button type from the GNOME configuration), harmless but log noise. To report: sctk-adwaita (unknown button layout in `gsettings`), winit (a clearer error for a missing compositor).
- **hayro (PDF).** The thumbnail of the first page needs a manual `font_resolver` with standard fonts (`FontQuery::Standard` / `Fallback`) and a manual conversion of `RenderSettings` to a scale; a default resolver (feature) would save 15 lines. The result (`take_unpremultiplied`) must be copied by hand into an RGBA buffer before passing it to imagia.
- **lofty (audio covers).** To call `tag.pictures()` / `title()` the traits (`TaggedFileExt`, `Accessor`) must be imported, and the compiler considers the import unused; the code keeps `let _unused: &dyn Accessor = t;`. A prelude (`lofty::prelude::*`) would solve it if it exists in the version used (to check).
- **md-5 0.11 and `cfg-if`.** After adding imagia (`cfg-if ^1.0.5`) the old `Cargo.lock` had `cfg-if 1.0.4` and `cargo build` failed on version resolution until `cargo update`.
- **zbus 6.6** (UDisks2). Async-only API (no `blocking` from 5.x), so every call is a `block_on` on a short tokio runtime; `OwnedValue` was renamed `OwnedVariant` (old aliases in `zbus::zvariant` are deprecated and warn); `MessageStream` needs `futures-lite` or `futures-util` for `.next()` (no `StreamExt` re-export).
- **trash.** `trash::delete_all` is blocking (called from a worker thread). **opener.** `opener::open` returns an error only after the helper process starts, so in the mock it is disabled at the application level, not the library level.
- **External tools** (`gio`, `ffmpegthumbnailer`, `pkexec`) are called as processes; this is application debt, not a library defect.
