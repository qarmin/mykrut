# TODO

Only open work. Remove an item when it is done; what exists is described in [`COMPARISONS.md`](COMPARISONS.md), why it is so in [`DECISIONS.md`](DECISIONS.md). The previous Slint implementation is in git history (commit `5d99965`), use it as the reference for behavior.

## Reported from use

- A plain click leaves the drag state on (`drag_files` in pointer.rs is set at the press and cleared only by a drag's release in band.rs `drag_end` or a press on the background). Any folder or tab the pointer then rests on for 0.7 s opens by itself (spring.rs), without a button held. Reproduced in a harness test: one click on a folder, pointer moved onto the next one, 1.5 s, the second folder is open. Clear the state on every release and navigation, and let `DropOver` / `TabHover` count only while a drag really moves.
- Spring-loaded folders and tabs themselves (spring.rs): the user does not want folders to open by hovering; remove, or make it a setting that is off by default. TODO decision.
- A quick third click opens the next folder: `clicks >= 2` in pointer.rs also takes the third press, which lands on the first row of the folder just opened (reproduced in a harness test). A file is started twice the same way. Act on exactly the second press and ignore presses that belong to a click begun in the folder before.
- Sidebar: replace the "Places" and "Tree" text buttons at the top (side_tree.rs `sidebar_modes`) with small icon buttons at the bottom of the sidebar, like Nemo.
- Split view: remove the bar of each pane (pane_bar.rs `pane_bar`). As in Nemo there is one path bar, in the toolbar, and it belongs to the pane clicked last; the active pane still needs a quiet mark. Where the pane bars' view button and the history menus go: the toolbar already has them.
- Disks: a disk mounted outside `/media`, `/run/media` and `/mnt` (such as an own disk mounted at `~/Projekty` or `/data`) is missing in the sidebar, only `/` is listed: `USER_MOUNTS` in udisks.rs `device_of` drops it. List every real file system with its name, usage strip and mount point, and leave out only what the user never opens (`/boot`, the EFI partition, swap, snap and loop mounts, bind mounts and btrfs subvolumes of a disk already listed).
- Unmounted internal partitions (a Windows or data partition) and locked internal LUKS volumes are not listed either, because UDisks marks internal drives with `HintSystem`; Nemo lists them and a click mounts them.
- Several looks to choose from, not only dark and light: a light Nemo style (Mint-like), neon, high contrast and maybe the colors of the first version. In the way: `palette::apply(theme, dark: bool)` and `theme_for(dark, ..)` know two palettes; the choice is stored as two booleans (theme_mode.rs, settings.rs), it should be a style name plus light / dark / system; success, warning and danger colors, shadows and corner radii come from zelazo and are not part of `Palette`; selected text has no color of its own; folder shades (folder_color.rs) and the fills of `app/assets/icons/color/` are fixed; tests_colors.rs, palette.rs and `both_themes` assume two themes. zelazo has `Theme::neon()`, `Theme::high_contrast()` and `Theme::from_toml`, so a style could be a data file.
- Go through "Beyond Nemo: to review" in [`COMPARISONS.md`](COMPARISONS.md) and decide what is removed, hidden behind a setting or kept. TODO decision.

## Files can be lost

- Moving a folder to another file system deletes a file that was skipped in a conflict: before removing the source, moving.rs (`EXDEV` branch) checks errors and cancel, not `skipped`. It also removes files that arrived in the source after its names were read. Remove only what was copied and keep a folder that is not empty.
- Cancelling such a move removes the whole destination folder, also what another transfer merged into it meanwhile (moving.rs, `remove_tree_forcing_own_folders(dest)`).
- Undo after a merge moves the whole destination folder to the trash (copy) or back to the source (move), with the files it held before (transfer_ui.rs records the folder itself, undo.rs). Undo of "Replace" does not bring the old file back and still says it was undone.
- A drop beside the list still moves files: band.rs `drag_end` checks only x and `Band::hits` clamps y, so a release on the column header, toolbar or status bar counts as a row, often a folder; in a split view a release on empty sidebar moves the files to the other pane. A drop needs a target under the pointer, else nothing happens.
- In a split view a drop on a folder of the other pane goes to that pane's current folder although the folder is highlighted (band.rs, the `other_pane` fallback).
- Escape does not cancel a drag of files, the release still moves them (nav.rs).
- While a folder loads, the old entries stay listed under the new path (`Tab::navigate` keeps `all` and `order`), so Ctrl+A and Delete in that moment trash files of the old folder.
- Compressing passes bare file names to `tar` and `7z` (archive.rs `compress`): a name starting with `-` is read as an option, so crafted names such as `--checkpoint-action=exec=...` run a command and `--remove-files` deletes the originals; `7z` also reads `@name` as a list file. Pass `./name` after `--`.
- Compressing items of search results or expanded folders uses only their names in the current folder: it fails, or silently packs another file of the same name (archive.rs `relative`).
- "Replace all" answered for a file also replaces whole folders of the same name for good (transfer.rs `remembered`); a folder that would be replaced always needs its own question.
- When the trash refuses one item, the rest is not tried, and the dialog offers to delete all of them for good (file_actions.rs `trash_paths`, trash_failed.rs).
- Closing the window during a copy, move or compression ends it without a question and leaves a cut file under its final name (view.rs, model.rs, transfer.rs).
- The end of a copied file is not synced or checked before a move deletes its source, so a late write error of a network file system can be missed (run_state.rs `copy_file_chunked`). To check on a real mount.
- Delete inside the trash trashes the item again and loses where it came from; Nemo asks to delete it for good. Ctrl+V, Cut, Rename and new files should be off there, and Shift+Delete leaves the `.trashinfo` behind (nav.rs, file_actions.rs, actions.rs).
- An undo that fails halfway goes back on the stack whole, fails on its first file from then on and blocks every older step (undo.rs).
- Two windows overwrite each other's settings, bookmarks, stars, pins and servers: each is read at start and written whole (init.rs, zoom.rs `persist`, bookmarks.rs, path_set.rs, servers.rs). Read again before writing, write only what changed, and watch the files.
- One syntax error in settings.toml, bookmarks.toml, starred.toml or servers.toml makes the file start empty and the next save overwrites it. Keep the broken file as a copy and say so.
- The answer to a file conflict carries no transfer id: with two transfers asking, a click can answer the other one (transfer_ui.rs).
- Bulk rename and F2 write a name that is not valid UTF-8 back with replacement characters even when the rule does not change it (bulk.rs, dialog_start.rs).
- "Empty trash" reports success when items could not be removed (trash_io.rs, actions.rs); a second permanent delete takes the Cancel button of the first (deleting.rs has one slot).

## Selecting, dragging and moving around

- Dragging one of several selected files drags only that one, the others lose their selection: `select_row` clears the selection at the press, before the dragged paths are read (pointer.rs; reproduced in a harness test, 5 selected, 1 dragged). Narrow the selection only on a release without a drag.
- Ctrl or Shift held at the press starts a rubber band instead of dragging the files; in Nemo Ctrl+drag copies (pointer.rs).
- Ctrl+drag from the empty space clears the selection instead of adding to it (`BackgroundDown` ignores the keys).
- The first Shift+click or Shift+arrow in a folder, and the first after inverting, sets no anchor, so the range is one item short (tab_select.rs).
- Files dropped from another program always go into the active pane, not into the pane or folder under the pointer (`DropFiles` carries no place).
- The scroll position goes over to the next folder, because the list key is that of the tab, and is lost when another tab is shown and left again (list_view.rs, scroll_goal.rs). To look at on the screen; each tab and history step should keep its own.
- Typing a name goes on in the folder just opened: "do", Enter, "p" looks for "dop" (`navigate` does not end the typing).
- In the icon view Up in the first row jumps to the first item and Down in the last row to the last one.
- Changing the view in one folder also changes folders and panes never set, and a reload can switch the other pane or a background tab to it (`default_view`, streaming.rs). Read the view when a folder is opened, never on a reload, and take a fixed default from the settings.
- In a split view only Size and Modified are drawn even on a wide window while the header menu ticks more; Ctrl+Tab and the wheel over the tabs switch only between the panes; closing a pane's tab can show a third tab (columns.rs, tab_mgmt.rs).
- Expanded folders: a reload drops the selection inside them, changes by other programs do not show (only the tab's folder is watched), and in the icon view the children stay mixed in with no way to fold them.
- Recent, Starred and search are not places of their own: Back skips the folder they were opened from, Ctrl+V pastes into the hidden folder behind them, and sorting or the view is saved for that folder.
- Search results keep deleted and renamed items, and F5 does not search again.
- The watch of a folder starts after its listing has ended, so a file made in between is missing until the next change; an open folder that is deleted elsewhere stays on the screen.

## Menus, dialogs and shortcuts

- "Open terminal here", "Open as root" and "Open in new window" of the empty-space menu act on the folder still selected, not on the one shown; a right click on empty space should clear the selection (menu.rs `open_menu`).
- "Open with..." on a folder does nothing (openwith.rs); offer the applications of `inode/directory` or leave it out.
- "Paste into folder" is missing for files copied in another program or window, since the item menu asks only mykrut's own clipboard; "Paste" beside it on a folder is one entry too many (menu.rs).
- The same folder has different menus as a place, bookmark, tree row, crumb and device (a bookmark has no terminal, copy path or properties, a tree row no cut, copy, rename or trash). One base list for a folder.
- Keys that differ from Nemo: Ctrl+N makes a file (Nemo: new window), Ctrl+1 / 2 / 3 pick tabs (Nemo: view modes, tabs are on Alt+number, which works here too), F6 is bulk rename (Nemo: other pane), Ctrl+W on the last tab does nothing (Nemo closes the window), Ctrl+Q closes one window only. TODO decision.
- The Shortcuts page does not say when a chord replaces a built-in key outside the menu bar (Ctrl+1, F6, Shift+Delete), and the context menus go on showing the old keys.
- Dialogs that close and lose the text on an error: Open with (a command that cannot start), Connect to server (Enter with an unfinished address), Select matching (an invalid pattern).
- The conflict dialog has a rename field, five answers and Cancel at once; simplify.
- Settings: "Grid item size" and "Thumbnail size" are easily confused, and the thumbnail options are on two pages. `--help` lists the developer options among the others.
- "Clear list" in Recent empties the list of the whole desktop without a question.

## Starting programs

- `Exec` lines are split at spaces, so quoted paths, `--file=%f` and `%%` do not work, neither in the typed command (default_app.rs); the parser of the Nemo actions in core handles quotes.
- Applications with `Terminal=true` start without a terminal, so nothing is seen.
- With several files an application that takes one (`%f`, `%u`) gets only the first; start it once per file.
- The type for "Open with" is guessed from the extension with `mime_guess`, so "Always use" on a `.py` changes all plain text files and a file without an extension has no type; use the shared MIME database that core reads already.
- The default application is looked up only in `mimeapps.list`: `x-cinnamon-mimeapps.list` and the other desktop files, `/etc/xdg` and `mimeinfo.cache` are missing.
- A program that cannot start (no terminal, no `pkexec`, a failed `xdg-open`, a broken script) is only logged; say it in the window.
- Started programs are never waited for and stay as zombies until mykrut ends (spawn.rs, default_app.rs).
- "Show in folder": mykrut takes the bus name also when Nemo is installed but not running, so browsers open mykrut; off by default. A request with a server address mounts it and saves the server; accept local paths only (show_service.rs, show_request.rs).
- `mykrut trash:///`, `recent:///` and `computer:///` are taken for servers. To check, may end in a password question.

## Foundation and build

- `justfile`: check that `run`, `runr`, `binaries` and the `*-sys` check still make sense without Slint; decide on cargo-zigbuild with the wgpu/glow stack.
- CI: zelazo and imagia are path dependencies on sibling checkouts, so a CI build must clone both next to mykrut (or switch back to git dependencies once the needed changes are pushed).

## Interface

- Breadcrumbs: how many fit is estimated from the character count (`crumbs_that_fit`), since a view cannot measure text; use real widths when zelazo offers them.
- Split view: a drop after a tab was switched by springing open under the dragged files is lost, the pane has no stable slot yet (spring.rs).
- Folder tree (side_tree.rs): a wheel turned during a drag moves the drop targets one frame late; an unlisted folder shows an expander until it is opened; an expanded folder is read again only when it is the active one and reloads.
- Starred and pinned items and folder icons do not follow renames and moves made outside mykrut (starred.rs, pinned.rs, folder_color.rs, folder_picture.rs).
- Quick preview: no playing of audio and video.
- Nemo actions: `Comment` is not shown (a menu entry has no tooltip).
- Compact view scrolls vertically, Nemo's scrolls sideways.
- Drag out to other applications on native Wayland (drag_out.rs): zelazo answers Unsupported, so the drag stays inside.

## Translation

- Still English: rarer texts passed through from tools and services (gio and udisks where `DeviceError` has no case, archive tools), system errors `errors.rs` has no words for, and the full date format (ISO in every language).
- No language other than English and Polish.

## Devices and remote

- The list of devices probably renews itself for ever: listing reads the gvfs folder, whose watch does not filter access events, so every listing starts the next one after 250 ms with a `gio` process (devices.rs, phones.rs). To check on a desktop with gvfs, `pgrep -n gio`; watcher.rs already filters such events.
- A password typed inside a server address becomes an argument of `gio mount`, visible in the process list, and can show up in an error (remote.rs). Take it out and pass it on the input.
- The login dialog has no user and domain fields and does not show the question about an unknown ssh host key; the password is sent as the first answer whatever was asked (remote.rs, password_dialog.rs).
- The unlock dialog keeps the position of the disk, not its id, so a stick plugged in meanwhile can get the passphrase (devices.rs).
- A mounted `sftp://me@host` also opens for `sftp://root@host` or `ftp://host`: user, port and protocol are not compared (remote.rs).
- A slow server or phone opens in whatever tab is active when the mount ends.
- Tree mode shows no devices, trash, bookmarks, Recent or servers; Recent and a bookmark or tree row can be highlighted at the same time.
- Bookmarks of GTK (`~/.config/gtk-3.0/bookmarks`), shared by Nemo and the file dialogs, are not read. TODO decision.
- Every server once connected is saved in the sidebar without asking, and "Servers", "Network" and "Connect to server..." always take three lines.
- Watching the gvfs directory works only if it exists at startup.

## Performance

- Disk access on the UI thread, which freezes the window on a dead network mount: a typed path (`is_dir` in model.rs), a failed bookmark, `statfs` before thumbnails (thumbs.rs), adding watches, the counts of selected folders (selection.rs), the name check of the bulk rename at every key, the check at a drop (place_drop.rs), the trash and the free space every 2 s (window_state.rs).
- Listings, thumbnails, search and `gio` share one small thread pool, and `gio` has no time limit or Cancel: a few attempts on a dead server leave local folders on "Loading".
- Search enters `/proc`, `/sys`, other disks and network mounts, reads a named pipe for ever with Contents on, goes on after its tab is closed, and stops at 5000 results without saying so (search_walk.rs).
- Thumbnails: no size limit by default (a 2 GB PDF is read whole), `ffmpegthumbnailer` has no time limit, "Local only" looks at the folder of the tab, so it does not hold in Recent, Starred and search; an edited picture keeps its old thumbnail until the settings change or a restart; 512 px files are made while at most 256 px are shown, and thumbnails other programs made in another size are not reused (thumbs.rs, thumb_limit.rs, core thumbnails).
- Quick preview: a slow load that ends late can blank the picture shown now, and holding an arrow key loads every file passed (preview.rs).
- Sorting and selecting everything in a folder of 100k items run on the UI thread (see [`results/PERFORMANCE.md`](results/PERFORMANCE.md)).
- No equivalent of the old watchdog for a stalled window (F12 shows frame times).

## Mock mode and tests

- No in-memory backend (a service trait), so no `--scenario` replay; fake devices are only listed, opening one is refused; in-process tests cannot use the mock mode, `enter()` sets environment variables.
- `--explore` is not wired, and `--screen` renders headless only, not in a window.
- Explorer seeds that start on a screen cover 4 screens.

## Verify

Written, but only tested against fakes or samples, because the container has none of these:

- The application icon and desktop entry on a real desktop: the taskbar icon under X11, a Wayland compositor matching the window to the entry (`just install-desktop`).
- "Show in folder" with a real browser and session bus (`just install-show-in-folder`), tested on a private dbus-daemon.
- Set as wallpaper on GNOME, Cinnamon, MATE, XFCE, KDE and COSMIC; whether cosmic-bg picks up the changed `source` line live.
- Undo of moving to the trash against the real trash.
- Drag out under X11 and XWayland to a real receiver.
- A copy onto a real FAT or exFAT mount, for names the file system refuses (`FileOpError::NameNotAllowed`).
- Removable drives: eject and power-off, disk images, LUKS volumes (a fake UDisks2 service so far).
- A phone or camera over MTP and PTP (phones.rs, sample output so far).
- Scanning the network with avahi (network.rs) and the list of shares of a Samba server (shares.rs), sample output so far.
- Thumbnails through ffmpegthumbnailer and through real installed thumbnailers inside bubblewrap (gnome-epub-thumbnailer, gsf-office-thumbnailer, a font thumbnailer).
- A thumbnail of a real camera RAW file.
- The chunked listing of a big folder on a slow network mount.
