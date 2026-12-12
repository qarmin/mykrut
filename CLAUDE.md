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
