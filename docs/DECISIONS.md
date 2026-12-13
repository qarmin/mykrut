# Decisions

## Goals

- A fast, modern file manager for Linux, built with zelazo (UI) and imagia (images). Heavily inspired by Nemo; written to avoid its crashes and slow icon handling.

## Design

- Linux only: the app uses udisks, MTP and inotify, and no Windows or macOS support is planned.
- No automatic folder watching by default, to stay lean in directories with thousands of files; an opt-in inotify watcher is in the settings dialog.
- Thumbnails are loaded asynchronously by imagia under a memory budget, so a folder with 100k files does not block the UI (numbers in `docs/PERFORMANCE.md`).
- Devices are managed through `lsblk` and `udisksctl`.
- `--mock` (`MYKRUT_MOCK=1`, `just mock`) runs on generated sample data and touches no real files, so destructive operations can be tried safely.
- zelazo is a git dependency; problems found in it and in imagia are collected in `docs/EXTERNAL_DEPS.md`.
