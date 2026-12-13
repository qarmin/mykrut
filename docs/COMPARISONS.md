# Comparisons

Feature matrix of mykrut against other file managers. Each compared application is one column, so a new one (for example cosmic-files) is added as one more column and one more note per row group. Cell values: **yes**, **no**, **partial** (with the reason after it).

Compared versions:

- mykrut: the `egui-rewrite` branch (zelazo GUI), current working tree.
- Nemo: 6.x (Linux Mint). Nemo is not installed on the development machine, so its column comes from general knowledge of the application and the exact version is to be confirmed.

## Matrix

| Area | Feature | Nemo | mykrut |
|---|---|---|---|
| Views | List view with columns | yes | yes (toggleable columns, per-folder sort) |
| Views | Grid / icon view | yes | yes (fixed width cells, clicks in the gaps hit the background) |
| Views | Compact view | yes | no |
| Views | Zoom of items | yes | partial (grid: Ctrl+wheel, pinch, Ctrl+0; list: none) |
| Views | Per-folder view and sort | yes | partial (sort per folder, view mode per tab) |
| Navigation | Breadcrumb path bar | yes | yes |
| Navigation | Editable location bar with completion | yes | partial (editable, no completion) |
| Navigation | Back / forward / up history | yes | yes (per tab and per pane) |
| Navigation | Places sidebar with bookmarks | yes | yes |
| Navigation | Tree sidebar | yes | no |
| Tabs and panes | Tabs | yes | yes (drag to reorder, drop files on a tab) |
| Tabs and panes | Two-pane split view | yes (F3) | yes (F3, copy and move to the other pane) |
| Selection | Rubber band | yes | yes |
| Selection | Keyboard selection, type-to-find | yes | yes |
| Drag and drop | Between panes, folders and tabs | yes | yes |
| Drag and drop | From other applications into a folder | yes | yes |
| Drag and drop | Out to other applications | yes | no (zelazo has no drag source) |
| Clipboard | Copy and paste files | yes | yes |
| Clipboard | Cut flag shared with other managers | yes | no (cut works inside mykrut only) |
| File operations | Copy / move with progress, pause, conflict dialog | partial (no pause) | yes |
| File operations | Rename, new file / folder | yes | yes |
| File operations | Bulk rename | no | yes (template patterns) |
| File operations | Undo / redo | partial (last action) | yes |
| File operations | Trash with restore | yes | yes |
| File operations | Archives: extract, compress | partial (extract and compress through actions) | yes (zip, 7z, tar) |
| Preview | Thumbnails | yes | yes (imagia, memory budget) |
| Preview | Quick preview with Space | no (extension only) | yes (image, text, PDF, video frame) |
| Preview | Properties dialog | yes | yes (deep size count) |
| Search | Search in a folder | yes | yes |
| Devices | Mount and unmount drives | yes | yes (udisks2) |
| Devices | Encrypted volumes | yes | yes (unlock and mount) |
| Devices | MTP phones | yes | partial (only when already mounted by gvfs) |
| Remote | Network locations (ssh, smb, ftp, dav) | yes | yes (through gio, remembered servers) |
| Remote | Network discovery | yes | no |
| Integration | Open with | yes | yes |
| Integration | Scripts, actions, plugins | yes | no |
| Behaviour | Folder watching | yes (always) | partial (opt-in, off by default) |
| Behaviour | Light and dark theme | yes (GTK) | yes |
| Behaviour | Window size and maximized state restored | yes | partial (no position) |
| Platform | Pure Rust, no GTK | no | yes |
| Platform | Headless GUI tests, mock mode | no | yes |

## Notes

- Ordered by what a daily user meets first; add rows at the end of a group.
- "partial" always names what is missing; open work is in [`TODO.md`](TODO.md), reasons for the design in [`DECISIONS.md`](DECISIONS.md).
- Update the mykrut column when a feature lands, in the same commit.
