# mykrut

Linux file manager in Rust on the zelazo GUI framework with imagia for all image work. Both are path dependencies on the local checkouts `../zelazo` and `../imagia` (a `[patch.crates-io]` makes zelazo use the same imagia); a mykrut build needs them next to this repo, and changes to them are committed in their own repos. No `image` crate, no other image crates.

## Layout

- `app/src` - the application, Elm style: `FileManager` (state in file_manager.rs, update in model.rs) implements `zelazo_app::App`; `Msg` (msg.rs) is the only way to change state; `update` returns a `Task` for background work (`Task::run`, `Task::timer`) and worker threads report back through `Inbox<Msg>`.
- `crates/core` - UI independent file operations, copy engine, thumbnails (imagia), trash, bulk rename, media metadata.
- `docs/results/PERFORMANCE.md` - measurements and how to reproduce them; `docs/EXTERNAL_DEPS.md` - notes on external dependencies (zelazo and imagia in depth, others briefly); `docs/TODO.md` - open work only (remove items when done).

## Workflow

- Tests drive the real view through `zelazo_test::Harness` (see `app/src/tests.rs` for the `harness()` helper). Every UI test should also assert `h.diagnostics()` is empty: it catches overflows, duplicate keys and missing glyphs.
- `h.save_png(...)` writes a screenshot (use ignored tests that write to `tmp/`), look at it to check UI changes.
- Node keys are unique per window: per-pane keys are prefixed with `t{tab}-`, so tests click `t0-row-3`, not `row-3`.
- `cargo clippy --all-targets` must be clean (the workspace lints forbid indexing and slicing that can panic, `unwrap` outside tests).
- Benchmarks are ignored tests in `app/src/perf.rs`, run with `cargo test --release -p mykrut large_directory -- --ignored --nocapture`.
- `just perf` walks through the whole application in release mode with folders of 10k and 100k files (`app/src/perf_scenarios.rs`), times every step and lists the slowest (`tmp/perf/last/summary.txt`); `just perf --baseline tmp/perf/OTHER` compares with an earlier run. A slow interaction found by hand becomes a step there first, then it is fixed.
- `just real-window` checks in real windows (Xvfb, weston) that the bars stay in place and an idle window draws nothing: run it after a change of the window frame or of the layout around the files.
- The git history at commit `5d99965` has the old Slint implementation, the behavior reference for features not ported yet.
- `app/src/screens.rs` is the registry of named states: `mykrut --screen ID --png FILE [--tree FILE]` (implies `--mock`, no window), `just shot ID [light]`, `just shots [light]`. A new UI state gets an id there; `tests_screens.rs` checks every id for diagnostics and unnamed clickable nodes and runs the explorer and a pose sweep on some.
- `just real-window` (scripts/real_window.py) opens the binary in mock mode in real windows (Xvfb and weston, with and without mykrut's own frame, several sizes and scales) and checks the bounds of the bars. Run it after a change of the window layout: headless screens show no frame unless `h.set_window_frame` asks for it.
- `tests_golden.rs` compares a text summary of every screen with `app/tests/golden/<id>.tree`; after an intended UI change run `UPDATE_GOLDEN=1 cargo test -p mykrut golden`, read the diff with `git diff app/tests/golden` and look at `just shot ID`.
- `just perf` walks through the whole application in release mode and lists the slowest steps (`docs/results/PERFORMANCE.md`); `just real-window` checks the layout and the idle frames in real windows under Xvfb and weston; run them after a change of the frame of the window, of a list or of anything periodic.
- After a visible change run `just film NAME --film-frames` for the film that shows it and look at the pictures: a walk shows what single screens hide (bars that jump, menus that stay open).
- Mock mode (`--mock`, `just run-mock`) accepts `--latency MS` and `--fail-rate P` (`mock_chaos.rs`): delay and failure of listings and file operations, so loading and error states can be seen. It never touches real data (see `mock.rs` and `tests/mock_mode.rs`).

## Rules

- A change of the layout (bars, sidebar, window frame) keeps `app/src/tests_layout.rs` true: the status bar is the lowest thing in the window, and folders, tabs and sidebar modes move nothing around the files. Faults of the real window do not show in the harness, so run `just real-window` (mock mode in its own Xvfb and weston, needs no display) after touching `view.rs`, `window_state.rs` or the frame.
- `just perf` walks through the application in release mode and times every step; run it before and after a change meant to be faster (`--baseline DIR`), numbers go to `docs/results/PERFORMANCE.md`.
- A new interactive element also gets a step in one of `app/films/*.toml` (`docs/FILMS.md`); check a script with `just film NAME --film-check` and look at frames from `--film-frames`. Films stay in `tmp/films/`.
- After every change run `just lint` (clippy with warnings as errors); run `cargo test -p mykrut` when behavior changed; cross builds, window tests and the long ignored explorer only when asked.
- Run and try the application with `just run-mock`, never the real one, unless the task is about real devices or the real trash. `just run` is the real service.
- A new UI state gets a registry id (`screens.rs`), a harness test and a pass of the explorer; look at its PNG (`just shot ID`, then read `tmp/screens/ID.png`).
- Keys, ids and options are constants and enums; no `match` on a string literal in the logic. Per-pane node keys are built by one function and prefixed with `t{tab}-`.
- A problem or wish about zelazo, imagia or another dependency goes into `docs/EXTERNAL_DEPS.md` (and the raw notes in `tmp/ZELAZO_NOTES.md`) immediately, with a minimal repro and the workaround; never report upstream without being asked.

## Docs

- `README.md` what it is and how to run it.
- `docs/results/PERFORMANCE.md` measurements of the in-tree benchmarks and how to reproduce them.
- `docs/COMPARISONS.md` feature matrix as a table, one column per compared file manager (Nemo, Nautilus, cosmic-files, mykrut); update the mykrut column when a feature lands.
- `docs/EXTERNAL_DEPS.md` problems in zelazo, imagia and other dependencies, with workarounds.
- `docs/FILMS.md` how to make films of the application (`just film NAME`, `just films`) and write their scripts in `app/films`; read before changing or adding one.
- `docs/TODO.md` open work only; delete an item when it is done.
- `docs/DECISIONS.md` design decisions with the reason for each, non-goals and open questions; read before changing the design.
