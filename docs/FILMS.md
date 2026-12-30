# Films

Short films of mykrut made without a window from the scripts in `app/films`: a presentation and walks that click through every part of the application. They run on the mock home folder (never real data) and are deterministic; the format is that of zelazo (`../zelazo/docs/FILMS.md`), this file says only what mykrut adds.

- `just film NAME` makes `tmp/films/NAME/NAME.mp4` (needs `ffmpeg`), `just films` makes all of them.
- `just film NAME --film-check` carries out the steps without drawing: a missing node, an overflow or another diagnostic stops it with the number of the step. The test `the_scripts_of_the_films_can_be_carried_out` does it for every script, so a change of a key or of the order of a menu shows up there.
- `just film NAME --film-frames --film-at 1500,3000` writes pictures of these moments; look at them after every visible change.

## Scripts

- `tour.toml` presentation of the application.
- `toolbar.toml` toolbar, path bar and sidebar; `menus.toml` every menu; `dialogs.toml` dialogs and settings; `files.toml` selecting, sorting, zoom, copying, undo; `places.toml` tabs, tree, search, recent, starred, trash; `settings.toml` every control of the settings; `controls.toml` what the others pass by (conflicts, archives, servers, open with, panes, previews, the file chooser); `light.toml` a short walk in the light theme.

One step per line in the `step = [...]` array. A step has `at_ms` or, only here, `after_ms`: so long after the step above it began, which lets steps be added in the middle. A typed text lasts 70 ms a letter, a wheel turn 300 ms and a drag 600 ms; the next step must not begin earlier.

Besides `caption`, `press`, `type` and `scroll` (fields in zelazo's document):

| action | fields | what it does |
| --- | --- | --- |
| `open` | `path` | the folder below the home folder, `""` for home itself |
| `screen` | `id` | a named state of `screens.rs` |
| `theme` | `theme` | `dark`, `light` or `system` |
| `key` | `chord` | keys for whatever has the focus, `"Ctrl+Shift+N"` |
| `menu` | `target` | a click of the right button |
| `double` | `target` | a double click |
| `pick` | `target`, `ctrl`, `shift` | a click with keys held |
| `hover` | `target` | the pointer rests there |
| `drag` | `from`, `to` | from the middle of one node to the middle of another |

`setup` of a `[[variant]]` takes `theme` and `screen`. The variants of a script share one home folder, so a script that changes files has only one. Targets are node keys: `mykrut --screen ID --png FILE --tree FILE` lists those of a screen; rows and menu entries are counted from 0.

`film_home.rs` adds painted photographs (`Pictures/Holiday`) to the mock home folder.
