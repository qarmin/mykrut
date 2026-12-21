# Comparisons

Feature matrix of mykrut against other file managers, grouped by topic. Every group is one table with the same columns, so another application (cosmic-files is next) is added as one more column per table. Cells say **yes**, **no** or **partial** and then how it works; "partial" always names what is missing.

Compared versions:

- mykrut: branch `egui-rewrite` (zelazo GUI, imagia for images), current working tree.
- Nemo: 6.x (Linux Mint). Nemo is not installed on the development machine, so its column is from general knowledge and every cell is **to confirm** against a real install.

Open work for mykrut is in [`TODO.md`](TODO.md), the reasons for the design in [`DECISIONS.md`](DECISIONS.md). Update the mykrut column in the same commit as a feature.

## Views and display

| Feature | Nemo | mykrut |
|---|---|---|
| List view | yes, columns chosen in preferences, resizable | yes, Name always, Size / Modified / Type toggleable, resizable, header click sorts |
| Grid / icon view | yes, icons with captions, several caption modes | yes, fixed-width cells, free width shared as gaps, clicks in the gaps hit the background |
| Compact view | yes | no |
| Item zoom | yes, Ctrl+wheel and Ctrl+/-, per view | yes, Ctrl+wheel, touchpad pinch, Ctrl+/-, Ctrl+0 reset; grid item size and list row height are kept apart |
| View and sort memory | yes, per folder (metadata in the folder) | partial, sort per folder (settings file), view mode per tab |
| Folders first, hidden files | yes, Ctrl+H | yes, Ctrl+H, global |
| Icon theme | yes, GTK icon theme | partial, bundled SVG icon set, two styles; no system icon theme lookup |
| Dark / light | yes, follows the GTK theme | yes, own dark and light theme, switch in settings |
| HiDPI, mixed-DPI monitors | partial, known icon flicker on mixed DPI | yes, per-window scale factor from the toolkit |

## Navigation

| Feature | Nemo | mykrut |
|---|---|---|
| Path bar | yes, breadcrumbs or text (Ctrl+L) | yes, breadcrumbs that fold into `...`, Ctrl+L edits as text |
| Location completion | yes, Tab completes | yes, Tab completes folder names (any case if no exact match, `~` for home), a second Tab names the candidates in the status line; no dropdown |
| History | yes, back / forward / up, Alt+arrows | yes, per tab and per pane, Alt+arrows, Backspace is up |
| Sidebar | yes, places, devices, bookmarks, tree mode | partial, places, bookmarks, devices with usage bars, servers; no tree mode |
| Bookmarks | yes, Ctrl+D, edit dialog | yes, Ctrl+D, context menu to add |
| Recent files | yes | no |
| Open item location from search or trash | yes | yes, "Open item location" |
| Window size, maximized | yes | partial, both restored; window position is not |

## Tabs and panes

| Feature | Nemo | mykrut |
|---|---|---|
| Tabs | yes, Ctrl+T / W, reorder by drag | yes, same keys, reorder by drag, Ctrl+1..9, Ctrl+Tab, wheel scrolls the strip |
| Two-pane split | yes, F3, each pane has its own location | yes, F3, each pane has its own history and path bar |
| Move or copy to the other pane | yes, menu and drag | yes, Shift+F5 copy, Shift+F6 move, drag |
| Several windows | yes | no, tabs only |

## Selection and clicking

| Feature | Nemo | mykrut |
|---|---|---|
| Rubber band | yes, also from the empty space between icons | yes, list and grid, outline disappears on release |
| Click model | yes, double click (single click optional) | yes, double click or Enter opens, single click selects |
| Modifier clicks | yes, Ctrl toggles, Shift ranges | yes |
| Keyboard | yes, arrows, Home / End, Page keys, type-to-find | yes, same, Shift extends, type-to-find |
| Select all, invert, by pattern | yes, all, invert, pattern (Ctrl+S) | yes, Ctrl+A, Ctrl+Shift+I, Ctrl+S with `*`, `?`, `[...]` and several patterns separated by `;`, case ignored; also in the empty-space menu |
| Auto scroll while dragging | yes | partial, scrolls with the wheel; no edge scroll |

## Context menu

| Feature | Nemo | mykrut |
|---|---|---|
| Menu on an item | yes, GTK menu, open with submenu, copy / cut, rename, trash, properties, extension entries | yes, own popup layer: open (with the default app named), open with, open in new tab, rename, bulk rename, extract, compress, trash, copy, cut, paste, properties, open location, bookmark |
| Menu on empty space | yes, new folder, new document from templates, paste, arrange | partial, new folder, new file, paste, refresh, select all / matching / invert, sort, terminal, open as root; no templates |
| Shortcuts shown in the menu | yes | yes, right-aligned |
| Disabled entries | yes, greyed | yes, greyed (rename on many items, paste with nothing to paste) |
| Menu stays on screen | yes | yes, kept inside the window |
| Custom entries | yes, Nemo actions (`.nemo_action` files) and Python extensions | no |

## Plugins and automation

| Feature | Nemo | mykrut |
|---|---|---|
| Actions defined by files | yes, `.nemo_action` files with conditions and placeholders | no |
| Extensions in code | yes, Python and C extensions (nemo-python) | no, no plugin API planned |
| Scripts folder | yes, `~/.local/share/nemo/scripts` | no |
| Open with a typed command | yes | yes, the command is remembered in settings |
| Open terminal here / as root | yes, terminal here, root through an action or extension | yes, both built in |

## Copy, move and progress

| Feature | Nemo | mykrut |
|---|---|---|
| Where progress shows | yes, a progress window or sidebar-bottom list, one row per operation | partial, one modal dialog per operation |
| What it shows | yes, current file, percent, speed, time left | yes, current file name, bar, "N of M files, X of Y bytes", speed and time left (moving average, pauses not counted) |
| Pause and cancel | partial, cancel; pause not available | yes, Pause / Resume and Cancel |
| Conflict handling | yes, replace, skip, rename, apply to all | yes, overwrite, skip, keep both (`name (1)`), cancel, apply to all |
| Folder over folder | yes, merge | yes, merge silently |
| Move on one device | yes, rename | yes, `rename`, falls back to copy and delete across devices |
| Several operations at once | yes, queued | partial, one operation at a time |
| Undo | partial, last trash or move | yes, undo / redo stack, Ctrl+Z / Ctrl+Y; permanent delete is not undoable |
| Trash | yes, restore, empty, delete permanently | yes, restore, empty, Shift+Del with confirmation |
| Archives | partial, extract through the archive manager, compress as action | yes, extract here, compress to zip / 7z / tar, built in |
| Bulk rename | no | yes, template patterns, F6 |

## Clipboard and drag and drop

| Feature | Nemo | mykrut |
|---|---|---|
| Copy, cut, paste files | yes, GNOME clipboard targets, shared with other managers | partial, system clipboard for copy; cut is remembered inside mykrut only (no `x-special/gnome-copied-files` flag yet) |
| Drag between panes, tabs, folders | yes | yes, onto the other pane, a folder row (accent border), a tab label |
| Drop from other applications | yes | yes, files dropped in are copied into the folder |
| Drag out to other applications | yes | no, the toolkit has no drag source |
| Drag ghost, spring-loaded folders | yes | partial, a label with the item count follows the pointer; folders and tabs do not open by hovering |

## Thumbnails and preview

| Feature | Nemo | mykrut |
|---|---|---|
| Thumbnail cache | yes, freedesktop cache, sizes up to xx-large | yes, the same freedesktop cache (`normal` to `xx-large`) and negative `fail/` cache |
| How thumbnails are made | yes, external thumbnailer programs (`/usr/share/thumbnailers`), GdkPixbuf | yes, in process through imagia on a thread pool with a memory budget; PDF through hayro, audio cover through lofty, camera RAW embedded preview, video through `ffmpegthumbnailer` (needs the binary) |
| Image formats | partial, what GdkPixbuf and the thumbnailers support | yes, imagia: common raster formats, RAW; no `image` crate |
| Thousands of images in a folder | partial, thumbnails render slowly | yes, lazy, only visible items, bounded in-flight jobs; numbers in [`results/PERFORMANCE.md`](results/PERFORMANCE.md) |
| Quick preview | no, needs the Sushi-style extension | yes, Space: image, head of a text file, first PDF page, a video frame; arrows step |
| Properties | yes, tabs for basic, permissions, open with | yes, one dialog with deep directory size counting; permissions editing not yet |
| Media metadata | partial, image size in a column | yes, in Properties: image size and EXIF tags, audio and video tags and duration (lofty) |

## Search

| Feature | Nemo | mykrut |
|---|---|---|
| In-folder search | yes, Ctrl+F, recursive, by name and content through the indexer | partial, Ctrl+F, recursive name search; no content search, no indexer |
| Search results as a view | yes | yes, a results listing with "open item location" |
| Filters | yes, type, date, size | no |

## Devices and remote

| Feature | Nemo | mykrut |
|---|---|---|
| Mount, unmount, eject | yes, through gvfs / udisks | yes, udisks2 over D-Bus, signal driven, no polling |
| Encrypted volumes | yes | yes, passphrase dialog for removable drives; no re-lock |
| Disk images | partial, through an extension | yes, "Mount disk image" attaches read-only |
| MTP phones | yes, gvfs | partial, only when gvfs already mounted them; no unmounted detection |
| Network locations | yes, gvfs: smb, sftp, ftp, dav | yes, through `gio`, "Connect to server...", remembered without the password |
| Network discovery | yes, "Network" in the sidebar | partial, "Network" entry lists services found by `avahi-browse` (needs avahi-utils); no browsing of hosts' shares before connecting |
| Free space | yes | yes, status bar and sidebar usage bars |

## Configuration and behaviour

| Feature | Nemo | mykrut |
|---|---|---|
| Settings storage | yes, dconf / gsettings keys | yes, one TOML file in the config directory, edited in the settings dialog (Ctrl+,) or by hand |
| Settings dialog | yes, preferences with many tabs | partial, one dialog: theme, thumbnail size and memory budget, icon style, columns, automatic refresh |
| Folder watching | yes, always | partial, off by default to keep big folders fast, opt-in inotify |
| Large folders | partial | yes, first 2000 entries shown at once, the rest streams in chunks; 100k files measured |
| Keyboard shortcuts configurable | partial, GTK accelerators | no, fixed |
| Menu bar | yes | no, toolbar and context menus |
| Localization | yes | no, English only |

## Platform and development

| Feature | Nemo | mykrut |
|---|---|---|
| Toolkit | GTK3, C and Python | pure Rust, zelazo (CPU and GPU renderers) |
| Crash resistance | partial, crashes reported | yes, no panics in lints, headless explorer runs random input |
| Automated UI tests | no | yes, harness tests, golden trees per screen, an explorer |
| Safe try-out | no | yes, `--mock` sandbox that never touches real data |
