# mykrut

Linux file manager in Rust on the zelazo GUI framework (git dependency) with imagia for all image work. No `image` crate, no other image crates.

## Layout

- `app/src` - the application, Elm style: `FileManager` (model.rs) implements `zelazo_app::App`; `Msg` (msg.rs) is the only way to change state; `update` returns a `Task` for background work (`Task::run`, `Task::timer`) and worker threads report back through `Inbox<Msg>`.
- `crates/core` - UI independent file operations, copy engine, thumbnails (imagia), trash, bulk rename, media metadata.
- `docs/PERFORMANCE.md` - measurements and how to reproduce them; `external_deps.md` - Polish notes on external dependencies (zelazo and imagia in depth, others briefly); `TODO.md` - open work only (remove items when done).

## Workflow

- Tests drive the real view through `zelazo_test::Harness` (see `app/src/tests.rs` for the `harness()` helper). Every UI test should also assert `h.diagnostics()` is empty: it catches overflows, duplicate keys and missing glyphs.
- `h.save_png(...)` writes a screenshot (use ignored tests that write to `tmp/`), look at it to check UI changes.
- Node keys are unique per window: per-pane keys are prefixed with `t{tab}-`, so tests click `t0-row-3`, not `row-3`.
- `cargo clippy --all-targets` must be clean (the workspace lints forbid indexing and slicing that can panic, `unwrap` outside tests).
- Benchmarks are ignored tests in `app/src/perf.rs`, run with `cargo test --release -p mykrut large_directory -- --ignored --nocapture`.
- Keep files under about 500 lines, no hard-wrapped prose in docs, plain hyphens only, comments only for a non-obvious why.
- The git history at commit `5d99965` has the old Slint implementation, the behavior reference for features not ported yet.
- `app/src/screens.rs` is the registry of named states: `mykrut --screen ID --png FILE [--tree FILE]` (implies `--mock`, no window), `just shot ID`, `just shots`. A new UI state gets an id there; `tests_screens.rs` checks every id for diagnostics and unnamed clickable nodes and runs the explorer and a pose sweep on some.
- `tests_golden.rs` compares a text summary of every screen with `app/tests/golden/<id>.tree`; after an intended UI change run `UPDATE_GOLDEN=1 cargo test -p mykrut golden`, read the diff with `git diff app/tests/golden` and look at `just shot ID`.
- Mock mode (`--mock`, `just run-mock`) accepts `--latency MS` and `--fail-rate P` (`mock_chaos.rs`): delay and failure of listings and file operations, so loading and error states can be seen. It never touches real data (see `mock.rs` and `tests/mock_mode.rs`).

## Rules for agents (from zelazo docs/BEST_PRACTICES.md, adapted)

- After every change run `just lint` (clippy with warnings as errors); run `cargo test -p mykrut` when behavior changed; cross builds, window tests and the long ignored explorer only when asked.
- Run and try the application with `just run-mock`, never the real one, unless the task is about real devices or the real trash. `just run` is the real service.
- A new UI state gets a registry id (`screens.rs`), a harness test and a pass of the explorer; look at its PNG (`just shot ID`, then read `tmp/screens/ID.png`).
- Keys, ids and options are constants and enums; no `match` on a string literal in the logic. Per-pane node keys are built by one function and prefixed with `t{tab}-`.
- Logging goes to stderr (stdout carries the control protocol and `--png` output).
- A problem or wish about zelazo, imagia or another dependency goes into `external_deps.md` (and the raw notes in `tmp/ZELAZO_NOTES.md`) immediately, with a minimal repro and the workaround; never report upstream without being asked.
- Commit locally after each finished unit of work with a green `just lint`; never push or open merge requests without being asked.
- Do not hard-wrap prose, no comments that restate the code, only the plain hyphen. Scratch files go to `tmp/` (ignored by git); when the user must run something, write one script there and give a single command.
