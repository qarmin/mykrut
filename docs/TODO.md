# TODO

Only open work. Remove an item when it is done; what exists is described in [`COMPARISONS.md`](COMPARISONS.md), why it is so in [`DECISIONS.md`](DECISIONS.md). The previous Slint implementation is in git history (commit `5d99965`), use it as the reference for behavior.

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

- Watching the gvfs directory works only if it exists at startup.

## Performance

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
