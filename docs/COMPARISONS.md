# Comparisons

Feature matrix of mykrut against other file managers, grouped by topic. Every group is one table with the same columns, so another application is added as one more column per table. Cells say **yes**, **no** or **partial** and then how it works; "partial" always names what is missing.

Compared versions:

- mykrut: branch `egui-rewrite` (zelazo GUI, imagia for images), current working tree.
- Nemo: 6.x (Linux Mint). Nemo is not installed on the development machine, so its column is from general knowledge and every cell is **to confirm** against a real install.
- Nautilus: 49 (GNOME 49). Not installed either; from general knowledge, every cell is **to confirm**.
- cosmic-files: 1.12.0 (commit `6f249f9` of pop-os/cosmic-files). Not installed; read from its source and translation strings (`i18n/en/cosmic_files.ftl`), cells that could not be told from them say "to confirm".

Open work for mykrut is in [`TODO.md`](TODO.md), the reasons for the design in [`DECISIONS.md`](DECISIONS.md). Update the mykrut column in the same commit as a feature.

## Views and display

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| List view | yes, columns chosen in preferences, resizable | yes, columns chosen per folder, header click sorts | yes, name, modified, size; header click sorts | yes, Name always, Size / Modified / Type / Permissions / Owner / Group toggleable in the settings and the header right-click menu, resizable, header click sorts (owner and group by id); a split pane shows only Size and Modified; the Type column shows the readable name of shared-mime-info in the UI language ("Plain text document", "Obraz PNG"; the bare MIME type when the database has none) and sorts by it, Properties adds the MIME type in brackets |
| Expandable folders in the list | yes, an expander on every folder row of the list view | yes, "Expandable folders in list view" setting, off by default | no | yes, Views setting "Expandable folders in the list view" (off by default): an expander on folder rows lists the folder indented under it (several levels, sorted like the folder), Right expands, Left steps to the parent and folds; expansions survive a reload, a new folder starts folded; not in search results, collections or the trash |
| Grid / icon view | yes, icons with captions, several caption modes | yes, icons with captions | yes, grid with captions, icon size and spacing settings | yes, fixed-width cells, free width shared as gaps, clicks in the gaps hit the background, names break into up to two lines and then end in an ellipsis, a caption line under the name (size or item count, modified, type; Views setting) |
| Compact view | yes | no, removed in GTK4 Nautilus | no | partial, small icons with the name beside them in as many columns as fit, scrolled vertically (Nemo's compact view scrolls sideways); View menu, zoom follows the list row height |
| Item zoom | yes, Ctrl+wheel and Ctrl+/-, per view | yes, Ctrl+/- and Ctrl+wheel | yes, Ctrl+/-, Ctrl+0 default size | yes, Ctrl+wheel, touchpad pinch, Ctrl+/-, Ctrl+0 reset; grid item size and list row height are kept apart |
| View and sort memory | yes, per folder (metadata in the folder) | yes, per folder (gvfs metadata) | partial, sort per folder is kept; view mode global (to confirm) | yes, sort and view (list or grid) per folder in the settings file; a folder never set opens in the view chosen last anywhere |
| Folders first, hidden files | yes, Ctrl+H | yes, Ctrl+H, folders first option | yes, show hidden files, list directories first | yes, Ctrl+H, global; "Sort folders before files" in the settings (on by default) |
| Item count of folders | yes, "N items" in the Size column; local files only / always / never | yes, "N items" in the Size column; on this computer only / all / never | yes, "N items" in the Size column | yes, "N items" in the Size column, counted on workers for the rows on screen, recounted when the folder changes; Behavior setting local only (network and FUSE mounts skipped) / all / never |
| Date format | yes, preference: a default format, ISO or the locale's, also "Today at 10:21" style (to confirm the list) | yes, "Simple" (10:21 for today, Yesterday, 22 Dec) or "Detailed" | partial, a setting for the time format (12 / 24 h), dates written by the locale (to confirm) | yes, Views setting "Dates in the list": Short ("Today 10:21", "Yesterday 10:21", "22 Dec", "22 Dec 2025", the default) or Full ("2026-12-22 10:21") for the Modified / Deleted column, grid captions and the details pane; Properties always gives the full date; month names translated |
| Icon theme | yes, GTK icon theme | yes, system icon theme | yes, COSMIC / system icon theme | yes, bundled SVG icon set (colored or monochrome) or the system icon theme (freedesktop lookup with inheritance, shared-mime-info icon names; SVG preferred, PNG at the closest size) |
| Dark / light | yes, follows the GTK theme | yes, follows libadwaita | yes, match desktop, dark, light | yes, own dark and light theme; Settings > Theme: System (follows the desktop's dark mode through the XDG portal and switches live), Dark, Light; "Use the accent color of the desktop" paints the accent in the desktop's color |
| HiDPI, mixed-DPI monitors | partial, known icon flicker on mixed DPI | yes, fractional scaling | yes, fractional scaling | yes, per-window scale factor from the toolkit |
| Empty states | partial, an empty folder shows nothing (to confirm) | yes, status pages with an icon: "Folder is Empty", "No Results Found", "Trash is Empty", "No Starred Files" | partial, "Empty folder", "Empty folder (has hidden items)", "No results found" | yes, a status page with an icon, a title and a help line: empty folder (with "It holds N hidden items" and a Show hidden files button when only hidden items are there), empty trash, nothing starred, no recent files, a search before anything is typed ("Search in FOLDER"), no results (with a Search file contents too button), a folder that cannot be listed (the error and Try again) |

## Navigation

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Path bar | yes, breadcrumbs or text (Ctrl+L) | yes, breadcrumbs, Ctrl+L edits as text; after going up the crumbs of the folders left stay | yes, breadcrumbs, editable location | yes, breadcrumbs that fold into `...` (the current folder is highlighted; the home folder is one "Home" crumb and the trash one "Trash" crumb, like Nautilus), Ctrl+L edits as text; after going up the crumbs of the folders left stay greyed and clickable until another branch is opened (they give way first in a narrow strip); a crumb's right click gives the folder menu (open, new tab / window, paste into, terminal, bookmark, star, copy path, properties), a middle click opens it in a background tab |
| Location completion | yes, Tab completes | yes, suggestions while typing | partial, type-to-search can enter a path (to confirm) | yes, while a path is typed the matching subfolders (up to 8, read off the UI thread) drop down under the field: Up / Down choose, Enter or a click opens; Tab completes folder names (any case if no exact match, `~` for home), a second Tab names the candidates in the status line |
| History | yes, back / forward / up, Alt+arrows | yes, back / forward, Alt+arrows | yes, back / forward, history menu | yes, per tab and per pane, Alt+arrows, Backspace is up; going up (or back or by a crumb) to a parent selects the folder it was entered through |
| Sidebar | yes, places, devices, bookmarks, tree mode | partial, places, bookmarks, devices, other locations; no tree | partial, home, recents, favorites, devices, networks, trash; no tree | yes, places, bookmarks, devices with usage bars, servers, a tooltip with the folder (`~/...`), mount point or server address of an entry; Places / Tree switch (Home and File System, lazy subfolders, current folder revealed, a row menu: open, new tab, new window, paste into, terminal, bookmark, star, copy path, properties; dropped files go into the row's folder, resting expands it), rows with folder icons (a place's own icon for its folder) |
| Bookmarks | yes, Ctrl+D, edit dialog | yes, Ctrl+D | yes, add to sidebar, rename the label | yes, Ctrl+D, context menu to add, dragged folders dropped on the "New bookmark" row the sidebar shows while they are dragged (like Nautilus); a bookmark's menu renames its label, moves it up or down, removes it; a bookmark row dragged onto another one moves there (the target row gets the accent border) |
| Recent files | yes | yes, Recent | yes, Recents (can be hidden) | yes, "Recent" in the sidebar lists the freedesktop recently used files (newest first, by time of use); "Remove from recent" in the item menu, "Clear list" in the bar and the background menu (the files stay) |
| Starred / favorite files | yes, Favorites: "Add to Favorites" in the item menu, a Favorites entry in the sidebar | yes, Starred: star in the item menu and a star column, Starred in the sidebar (tracked by localsearch) | no | yes, "Star" / "Unstar" in the item menu, Starred in the sidebar and the Go menu lists them from every folder, a star emblem on the icon in list and grid and over thumbnails, an optional Starred list column (a star per row, a click stars or unstars that item without touching the selection; a click on its star header sorts the starred items first, again last, and a new star moves its row at once), stars follow renames and moves made in mykrut (also undo / redo) |
| Open item location from search or trash | yes | yes | yes, open item location | yes, "Open item location" |
| Window size, maximized | yes | yes | yes (to confirm) | partial, both restored; window position is not |

## Tabs and panes

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Tabs | yes, Ctrl+T / W, reorder by drag, middle click opens a folder in a new tab | yes, Ctrl+T / W, reorder by drag, middle click opens a folder in a new tab, Ctrl+Shift+T restores a closed tab | yes, new tab, close tab, open in new tab | yes, same keys, reorder by drag, Ctrl+1..9, Ctrl+Tab, wheel scrolls the strip; Ctrl+Shift+T or File > "Reopen closed tab" brings back the last 20 closed tabs at their place with history and view; a middle click on a folder row, grid cell or sidebar place opens it in a background tab; a middle click on a tab label closes it, its right click menu has New tab, Move tab left / right, Close other tabs, Close tabs to the right, Close tab; tab labels carry the place icon (Music, Pictures...) |
| Reopen the last session at start | no (to confirm) | no, starts with one window on Home | yes, the session (open tabs) is restored at start, a setting (to confirm the default) | yes, Behavior setting "Reopen the tabs of the last session at start" (off by default): when started without a folder, the tabs of the last run come back in their order with the active tab and the split panes; folders that no longer exist are left out; the open tabs are saved by the 2 s window timer |
| Two-pane split | yes, F3, each pane has its own location | no | no | yes, F3, each pane has its own history and path bar, an accent line under the active pane's bar |
| Move or copy to the other pane | yes, menu and drag | no, copy to / move to through a folder chooser | no, copy to / move to dialogs | yes, Shift+F5 copy, Shift+F6 move, drag |
| Copy to / move to a chosen folder | partial, Copy to / Move to submenus with Home, Desktop and the other pane only (to confirm) | yes, folder chooser dialog | yes, folder chooser dialogs | yes, item menu and Edit menu open a folder chooser: places column (places, bookmarks, mounted devices), folder list, a New folder button (the new folder is chosen) (click chooses, double click or Enter goes in, Backspace up), refuses a folder into itself and a move into the same folder, starts in the other pane or the last destination |
| Make link | yes, "Make Link" in the item menu | partial, "Create Link" only with a hidden setting or Ctrl+M (to confirm) | to confirm | yes, "Make link" in the item menu and the Edit menu: "Link to NAME" beside the selection (relative target, `(1)` on a clash), undoable |
| Duplicate | no (to confirm) | no, copy and paste in the same folder | yes, Duplicate in the item menu (to confirm) | yes, Duplicate in the item menu and the Edit menu copies the selection beside it as "name (1)", undoable like any copy; not in the trash, search results or collections |
| New folder with selection | no | yes, "New Folder with Selection" in the item menu, named after what the names share | no | yes, "New folder with selection..." in the item menu: the name dialog suggests what the selected names share (digits and separators trimmed, else "New folder"), the items move in, the new folder is selected, undoable as one step; not offered in search results, Recent or Starred |
| Several windows | yes | yes | yes, new window | partial, "Open in new window" in the item and background menus starts another mykrut process; files move between windows through the system clipboard, or by dragging under X11 / XWayland |

## Selection and clicking

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Rubber band | yes, also from the empty space between icons | yes | yes | yes, list and grid, outline disappears on release |
| Click model | yes, double click (single click optional) | yes, double click (single click option was removed) | yes, double click or single click option | yes, double click or Enter opens, single click selects; "Open items with a single click" in the settings opens on a plain click (Ctrl / Shift clicks and drags still only select or move) |
| Modifier clicks | yes, Ctrl toggles, Shift ranges | yes | yes | yes |
| Executable text files | yes, asks: run, run in terminal, display (setting: ask, run, display) | yes, asks or runs or displays (setting) | to confirm | yes, a script with a shebang and the executable bit asks: Run, Run in Terminal, Display; setting Ask / Run / Open as text on the Behavior tab; binaries run directly; several files opened at once never run a script unasked |
| Keyboard | yes, arrows, Home / End, Page keys, type-to-find | partial, typing starts a search instead of jumping to a name | yes, arrows; type to search, enter a path or select the first match (setting) | yes, same, Shift extends, type-to-find or, with Behavior > "Typing in a folder: Starts a search", the first letter opens the search with it like Nautilus (Recent and Starred keep type-to-find); also the keys of the others: Ctrl+PageUp / PageDown and Alt+1..9 switch tabs, Ctrl+Shift+PageUp / PageDown move a tab, Ctrl+R reloads, Ctrl+M makes a link, F9 hides the sidebar, Ctrl+Q quits, Ctrl+Enter opens the selected folders in tabs, Shift+Enter in new windows, Alt+Down opens the selection, Ctrl+Shift+C copies the paths (of the folder with nothing selected; also Edit > Copy path); Shift+F10 or the Menu key opens the menu of the selected item at that item (the background menu with nothing selected) with its first entry focused, like GTK applications |
| Select all, invert, by pattern | yes, all, invert, pattern (Ctrl+S) | yes, all, invert (Ctrl+Shift+I), pattern (Ctrl+S) | partial, select all only | yes, Ctrl+A, Ctrl+Shift+I, Ctrl+S with `*`, `?`, `[...]` and several patterns separated by `;`, case ignored; also in the empty-space menu |
| Auto scroll while dragging | yes | yes | to confirm | yes, a rubber band or dragged files held near or past the top or bottom edge scroll the list or grid, faster the further out |

## Context menu

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Menu on an item | yes, GTK menu, open with submenu, copy / cut, rename, trash, properties, extension entries | yes, open with, cut / copy, move / copy to, rename, compress, trash, properties, scripts | yes, open with, open in new tab / window, cut / copy, copy to / move to, rename, compress, extract, trash, details, context actions | yes, own popup layer: open (with the default app named), an Open with submenu (the applications that declare the type of the selection, up to 12, then Other application... for the dialog; folders and mixed types get the dialog entry), open in new tab / window, rename, bulk rename, extract, compress, trash, copy, cut, copy to / move to, paste, paste into folder (a single folder with something to paste; also on sidebar tree rows), properties, open location, bookmark, star, new folder with selection, open in terminal (a single folder); entries that do not apply are left out (paste with nothing to paste, new tab / window for files, extract for non-archives) so the menu fits a 700 px window |
| Menu on empty space | yes, new folder, new document from templates, paste, arrange | yes, new folder, new document from templates, paste, select all, properties | partial, new folder, new file, paste, select all, open in terminal, sort, zoom | yes, new folder, new file, a New document submenu with up to 20 templates of the XDG templates folder, paste, refresh, select all / matching / invert, a Sort by submenu (the current key with its direction), terminal, open as root, properties of the folder (also Ctrl+I with nothing selected) |
| Shortcuts shown in the menu | yes | yes | yes | yes, right-aligned |
| Disabled entries | yes, greyed | yes | yes | yes, greyed (rename on many items, paste with nothing to paste) |
| Menu stays on screen | yes | yes | yes | yes, kept inside the window |
| Custom entries | yes, Nemo actions (`.nemo_action` files) and Python extensions | yes, scripts and Python extensions | partial, context actions that run a command on the selection, with a confirmation | yes, scripts and Nemo actions (see the next rows) |

## Plugins and automation

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Actions defined by files | yes, `.nemo_action` files with conditions and placeholders | no | partial, context actions (to confirm how they are defined) | partial, `.nemo_action` files from `~/.local/share/mykrut/actions`, Nemo's user and system action folders: Selection, Extensions, Mimetypes, Separator, Quote, Dependencies, Active and the %F %U %P %N %f %p placeholders; an action with Conditions is hidden |
| Extensions in code | yes, Python and C extensions (nemo-python) | yes, nautilus-python and C extensions | no | no, no plugin API planned |
| Scripts folder | yes, `~/.local/share/nemo/scripts` | yes, `~/.local/share/nautilus/scripts` | no | yes, executables in `~/.local/share/mykrut/scripts` show in a Scripts submenu of the item menu (subfolders as deeper submenus, 3 levels, at most 40 scripts, then "Open scripts folder") and run on the selection with the Nautilus and Nemo variables |
| Application chooser | yes, GTK application chooser with recommended and other applications, typing searches the list (to confirm) | yes, a dialog with the recommended applications, the others behind a button, a search (to confirm) | yes, an Open with dialog with a search field over the applications | yes, "Other application...": every installed application with its icon, the recommended ones first, a search field focused at once that narrows the list by name or program, Up / Down choose, Enter opens, a typed command, "Always use this application" |
| Open with a typed command | yes | no | no, application chooser only | yes, the command is remembered in settings |
| Open terminal here / as root | yes, terminal here, root through an action or extension | partial, only through an extension (nautilus-open-any-terminal); root no | partial, open in terminal; root no | yes, both built in |

## Copy, move and progress

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Where progress shows | yes, a progress window or sidebar-bottom list, one row per operation | yes, a popover in the header bar, one row per operation | yes, a status area with every running operation and its percent, history of finished ones | yes, a panel above the status bar with one entry per operation (what goes where, bar, files and bytes, speed, time left, pause, cancel); a question about an existing file is a dialog; the last 20 finished ones are listed with their outcome behind a "Transfers (N)" status bar button |
| What it shows | yes, current file, percent, speed, time left | yes, current file, percent, speed, time left | partial, item count, folders and percent; no speed or time left (to confirm) | yes, current file name, bar, "N of M files, X of Y bytes", speed and time left (moving average, pauses not counted) |
| Pause and cancel | partial, cancel; pause not available | partial, cancel only | yes, pause / resume and cancel | yes, Pause / Resume and Cancel |
| Conflict handling | yes, replace, skip, rename, apply to all; both files' size and date shown | yes, replace, skip, rename, apply to all; both files' size and date shown | yes, replace, skip, keep both, apply to all; original file and replacement shown | yes, overwrite, skip, keep both (`name (1)`), rename to a typed name (the field starts with a free name, a taken one asks again), cancel, apply to all (overwrite, skip); the dialog shows the size and modification time of the original and of the replacement side by side, naming the newer and the older one (also for files inside a merged folder) |
| Folder over folder | yes, merge | yes, merge | yes, merge (to confirm) | yes, merge silently |
| Move on one device | yes, rename | yes, rename | yes, rename | yes, `rename`, falls back to copy and delete across devices |
| Several operations at once | yes, queued | yes, run in parallel | yes, run in parallel | yes, run in parallel, each on its own thread |
| Undo | partial, last trash or move | yes, Ctrl+Z / Ctrl+Shift+Z for most operations, an Undo button in the toast after trash, move and rename | partial, undo of the last operation from its notification | yes, undo / redo stack, Ctrl+Z / Ctrl+Y, the Edit menu names the step ("Undo rename"); after each step the status bar offers an "Undo rename" button for 8 seconds, like the Nautilus toast; swapped names and moves across file systems undo too; permanent delete is not undoable |
| Trash | yes, restore, empty, delete permanently | yes, restore, empty, delete permanently | yes, restore, empty, delete permanently | yes, restore, empty, Shift+Del with confirmation; the Trash view lists the cans of other mounted volumes (USB sticks, partitions) too, with their deletion times and an "Original location" column (the folder each item came from, `~` for home; a click on its header sorts by it) |
| Archives | partial, extract through the archive manager, compress as action | yes, extract and compress built in (gnome-autoar) | yes, extract (with password) and compress built in | yes, extract here or "Extract to..." a folder chosen in the folder chooser (each archive into a folder of its own, password asked when needed), compress to zip / 7z / tar, built in |
| Rename one item | yes, F2 edits the name in place in the view | yes, F2 opens a popover under the item with the name before the extension selected | yes, F2 edits the name in place (to confirm) | yes, F2 or Rename opens a popover under the row or grid cell (the list scrolls to the item first, a modal dialog only when it is not on screen), the name before the extension selected, Enter renames, Escape or a click elsewhere cancels, a hint for a slash, `.` / `..` or a leading dot |
| Bulk rename | no | yes, rename several files with a template or find and replace | no | yes, F2 or F6 on several items: a template (name, extension, number), find and replace (match case) or letter case (lower, upper, title; extension kept), a scrolling preview of every name with unchanged ones greyed, undoable as one step |

## Clipboard and drag and drop

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Copy, cut, paste files | yes, GNOME clipboard targets, shared with other managers | yes, GNOME clipboard targets | yes, shared with other file managers (to confirm the cut flag) | yes, the system clipboard carries `x-special/gnome-copied-files`, the URI list and the KDE cut mark: files cut in mykrut move when pasted in Nautilus, Nemo or Dolphin and files cut there move when pasted here; a cut is pasted once (the clipboard empties) |
| Drag between panes, tabs, folders | yes, also onto sidebar places | yes, onto folders, tabs and sidebar places | yes, onto folders and tabs (to confirm) | yes, onto the other pane, a folder row (accent border), a tab label, a sidebar place, bookmark, mounted device or tree folder (Trash trashes them) |
| Paste text or an image as a file | no | yes, pasted text or a picture becomes a new file | yes, pasted text, image or video becomes a new file | yes, with Ctrl+V or Paste a picture on the clipboard (when it holds no files) becomes "Pasted image.png" (or .jpg, .webp, .gif, .bmp after its type), else text becomes "Pasted text.txt" (`(1)` on a clash), undoable; a picture or text copied elsewhere enables Paste in the menus; no video |
| Drop from other applications | yes | yes | yes | yes, files dropped in are copied into the folder |
| Keys at the drop choose the action | yes, Ctrl copies, Shift moves, Alt asks | yes, Ctrl copies, Shift moves, Ctrl+Shift links (GTK), Alt asks | to confirm | yes, Ctrl copies, Shift moves, Ctrl+Shift makes "Link to NAME" links, Alt opens a menu at the pointer (Copy here, Move here, Link here, Cancel); the ghost and the status line name the action while dragging; no key moves on the same device and copies across devices |
| Drag out to other applications | yes | yes | yes | partial, selected files dragged past the window edge go on as a system drag (copy offered first, Shift offers move, Ctrl+Shift link; a move done by the receiver reloads the folder); X11 and XWayland only, on a native Wayland window the drag stays inside |
| Drag ghost, spring-loaded folders | yes | yes, folders open while hovering | partial, drag icon; spring loading to confirm | yes, a label with the item count follows the pointer anywhere in the window; a folder or tab label the files rest on for 0.7 s opens, and the opened folder takes the files on its background too |

## Thumbnails and preview

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Thumbnail cache | yes, freedesktop cache, sizes up to xx-large | yes, freedesktop cache | yes, freedesktop cache | yes, the same freedesktop cache (`normal` to `xx-large`) and negative `fail/` cache |
| How thumbnails are made | yes, external thumbnailer programs (`/usr/share/thumbnailers`), GdkPixbuf | yes, sandboxed external thumbnailers (gnome-desktop, bubblewrap) | yes, in process with the `image` crate plus external thumbnailers, a separate thumbnailer binary | yes, in process through imagia on a thread pool with a memory budget; PDF through hayro, audio cover through lofty, camera RAW embedded preview, video through `ffmpegthumbnailer` (needs the binary) |
| Image formats | partial, what GdkPixbuf and the thumbnailers support | partial, what gdk-pixbuf / glycin and the thumbnailers support | partial, what the `image` crate and the thumbnailers support, JPEG XL | yes, imagia: common raster formats, RAW; no `image` crate |
| Which folders get thumbnails | yes, local files only / always / never (and a file size limit) | yes, on this computer only / all files / never | partial, a file size limit for remote files (to confirm) | yes, Behavior setting Local only (network and FUSE mounts get icons) / All / Never, like the folder item counts; no file size limit |
| Thousands of images in a folder | partial, thumbnails render slowly | partial, known to be slow | to confirm | yes, lazy, only visible items, bounded in-flight jobs; numbers in [`results/PERFORMANCE.md`](results/PERFORMANCE.md) |
| Quick preview | no, needs the Sushi-style extension | partial, needs Sushi (separate package) | yes, gallery preview of images | yes, Space: image, head of a text file, first PDF page, a video frame; arrows step |
| Details pane | no | no | yes, "Show details" opens a side panel with a preview and the facts of the selection, with open actions | yes, View > "Show details pane" or F11: a pane at the right with a large thumbnail or icon, name, type, size (item count of a folder), modified, permissions, owner, media facts read in the background (image size in pixels, camera, audio and video tags and duration, up to 5 rows), location (in search results and Starred), Open and Properties buttons; several items show counts and the files size, no selection the folder's contents; remembered in the settings |
| Properties | yes, tabs for basic, permissions, open with | yes, basic, permissions, open with | yes, details pane with permissions and a checksum | yes, a dialog with tabs: General (the item's icon or thumbnail with its name and kind on top, readable type with the MIME type, location with an Open button that shows the item in its folder, size, times, deep directory size counting, the free space of a folder's file system with a usage bar), Media, Permissions (owner, checkboxes with Apply; a folder can apply them to everything inside, files keep their own execute bits), Open With (applications for the type, Set as default), Checksum (MD5, SHA-256, SHA-512 with progress and cancel, Copy, compare with a pasted digest); several items show the general facts and Permissions: a box that differs between them says "(mixed)", only the toggled boxes change and the other bits keep each item's own value (symbolic links left out) |
| Media metadata | partial, image size in a column | partial, image and audio / video properties | partial, image size (to confirm) | yes, in the Media tab of Properties: image size and EXIF tags (camera, lens, exposure, software), audio and video tags and duration (lofty) |

## Search

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| In-folder search | yes, Ctrl+F, recursive, by name and content through the indexer | yes, recursive, by name and content through localsearch (Tracker) | partial, recursive name search | yes, Ctrl+F, recursive name search, a Contents switch also matches text files (up to 16 MiB, binaries skipped) holding the query; no indexer, every search walks the disk |
| Search results as a view | yes | yes, the name with a Location column | yes | yes, a results listing: each result by its own name with a sortable Location column (its folder, `~` for home; also in Recent and Starred, narrower in a split pane), "open item location" in the item menu |
| Filters | yes, type, date, size | yes, type and date | no | yes, type (folders, documents, images, audio, video, archives), modified within a day / week / month / year and size class, usable without a query |

## Devices and remote

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Mount, unmount, eject | yes, through gvfs / udisks | yes, gvfs / udisks | yes, gvfs, eject | yes, udisks2 over D-Bus, signal driven, no polling |
| Encrypted volumes | yes | yes | to confirm | yes, passphrase dialog for removable drives; no re-lock |
| Disk images | partial, through an extension | yes, through gnome-disk-image-mounter | to confirm | yes, "Mount disk image" attaches read-only |
| MTP phones | yes, gvfs | yes, gvfs | yes, gvfs | partial, only when gvfs already mounted them; no unmounted detection |
| Network locations | yes, gvfs: smb, sftp, ftp, dav | yes, gvfs: smb, sftp, ftp, dav, nfs | yes, gvfs: smb, sftp, ftp, dav, nfs, afp; remember password | yes, through `gio`, "Connect to server..." (protocol buttons SSH / SMB / FTP / WebDAV / NFS set the scheme, an example address for the chosen one, Connect enabled once a server is named, "Recent servers" under the field: a click fills the address, a double click connects, like Nautilus), remembered without the password |
| Network discovery | yes, "Network" in the sidebar | yes, Other Locations | partial, Networks entry (to confirm what it lists) | partial, "Network" entry lists services found by `avahi-browse` (needs avahi-utils) as rows with the protocol icon, name and address, a click connects, "Search again" and "Connect to server..." buttons; no browsing of hosts' shares before connecting |
| Free space | yes | yes | yes | yes, status bar and sidebar usage bars |

## Configuration and behaviour

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Settings storage | yes, dconf / gsettings keys | yes, gsettings | yes, cosmic-config files | yes, one TOML file in the config directory, edited in the settings dialog (Ctrl+,) or by hand |
| Settings dialog | yes, preferences with many tabs | partial, a small preferences dialog | partial, theme, single click, type to search, recents | yes, a dialog with tabs: Appearance (theme, icon style, menu bar), Views (hidden files, folders first, columns, grid item size, thumbnail size), Behavior (single click, executable text files, typing finds a name or searches, automatic refresh, folder item counts, thumbnails), Shortcuts |
| Folder watching | yes, always | yes, always | yes, always (notify with debouncing) | partial, off by default to keep big folders fast, opt-in inotify |
| Large folders | partial | partial | to confirm | yes, first 2000 entries shown at once, the rest streams in chunks; 100k files measured |
| Keyboard shortcuts configurable | partial, GTK accelerators | no | no | yes, `~/.config/mykrut/data/shortcuts.toml` binds key chords (`"Ctrl+Alt+N" = "new-window"`) to any menu bar command before the built-in keys, and the menu bar shows them; the Shortcuts page of the settings lists every command with its keys, Change takes the next chord (plain letters and arrows refused, a chord taken from another command is named), Reset goes back to the built-in keys |
| Menu bar | yes | no, a hamburger menu | yes, File, Edit, View, Sort | yes, File, Edit, View, Go, Bookmarks with the shortcuts shown; can be hidden in the settings |
| Localization | yes | yes | yes, Fluent | partial, English and Polish (Settings > Appearance > Language: System follows `LC_ALL` / `LC_MESSAGES` / `LANG`, switches at once without a restart); menus, the sidebar, dialogs, properties, the status bar and counts with Polish plural forms are translated, sizes use the language's decimal comma and digit grouping ("1,18 MB (1 234 567 bajtów)"); errors passed through from system tools stay English |

## Platform and development

| Feature | Nemo | Nautilus | cosmic-files | mykrut |
|---|---|---|---|---|
| Toolkit | GTK3, C and Python | GTK4 and libadwaita, C | libcosmic (iced), Rust | pure Rust, zelazo (CPU and GPU renderers) |
| Crash resistance | partial, crashes reported | partial | partial, Rust, crashes on unexpected states reported | yes, no panics in lints, headless explorer runs random input |
| Automated UI tests | no | partial, unit tests, no UI driving | partial, unit tests | yes, harness tests, golden trees per screen, an explorer |
| Safe try-out | no | no | no | yes, `--mock` sandbox that never touches real data |
