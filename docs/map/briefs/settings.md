# Lane `settings`: a wide Settings popup with pages, and keys the user can change

Read `.lane/rules.md` first. This lane may change `crates/app` only. No new crate, no network.

**Start only after the lanes `extensions`, `post-clip` and `motion` are merged, or as told by the coordinator**: each of them adds rows to today's Settings, and this lane rebuilds the whole of it.

## Why

The owner, on 2026-12-04: "key bind とかも設定から詳しく変更できるようになってる？今の状態だと設定がかなり質素なので、pop up で横長にしたら。"

Settings today is one narrow column (480 px) of groups that grew a row at a time: it now holds the theme, the rail, Posting with a key field, Developer mode with a list of extensions, and it scrolls. Nothing in it can be found except by reading down. And the keys of every command are fixed in the code: a user cannot change one, cannot see them in one place, and cannot find out what a key does.

Two things, then: Settings becomes a wide popup with pages, like the settings of the editors this app's users already know; and one of its pages is Keys, where every command's key can be seen, searched and changed.

Read first: `docs/map/design.md` (all of it: this is the app's largest surface of small controls; the steps for sizes, rows, the states, the checklist in section 11), "型 B" and "型 C" in `docs/map/build.md`, all of `crates/app/src/shell/settings.rs` and everything it draws (`shell/publish_view.rs`, `shell/developer.rs`, `shell/extensions.rs`), `crates/app/src/shell/overlays.rs` (how a dialog is opened, sized and closed, and how it sits over web pages), all of `crates/app/src/commands.rs` (the registry: ids, titles, categories, keys, key contexts) and where its keys are bound (`shell/actions.rs`, `main.rs`), every view's own keys (the board's are compared with the registry by a test: find the others), `crates/app/src/persist.rs` and `store.rs` (how a setting is saved), and `crates/app/src/guide.rs` (the Guide links into Settings).

## What to build

### 1. The popup

- A dialog about 920 × 620, centred, that shrinks with the window; under about 680 wide it becomes one column with a chooser for the page on top; a window 640 × 480 must still be usable.
- Left: a field `Search settings`, then the pages. Right: the chosen page, scrolling by itself, its title on top.
- Pages, in this order, each holding what exists today plus what the three lanes named above added (nothing is dropped, nothing changes its saved key or its default):
  - **General**: the folder and start-up behaviour that exist today.
  - **Appearance**: theme, the rail's view buttons and names, animations.
  - **Browser and clips**: what concerns pages and clipping (the Clip button on posts, and whatever else exists).
  - **Posting**: Postiz (the address, the key, `Test connection`, the approval setting, the link to the guide).
  - **Keys**: part 2.
  - **Developer**: Developer mode with its explanation, and inside it Extensions.
  - **About**: the version, the licence, links to the Guide and to the notices of third-party work.
  If a setting fits none of these, say so in the report rather than inventing a page for one row.
- A row is: the name, one line that says what it does in plain words (write the missing ones; every row gets one), and its control on the right. Groups inside a page are separated by a hairline and a small heading. Use the app's parts and steps; no new kind of control unless a row needs one that does not exist.
- `Search settings` filters across all pages by name and description, shows the matches grouped by page, and `Enter` goes to the first; clearing it returns to the page that was open.
- The dialog opens on the page it was last on in this run (General the first time). Commands open it at a page: `Settings`, `Settings: Keys`, `Settings: Posting` (so the Guide's link and the menu can go straight there); `Ctrl+,` stays.
- Changes apply at once, as today; there is no Save button. A change that only takes effect after a restart says so beside the row.
- `Esc` closes; a click outside closes; focus starts in the search field; every control is reachable with `Tab`.

### 2. Keys

- A table of every command in the registry, grouped by the categories the palette uses: the command's name, its key drawn as key caps, and whether it is the default or changed.
- A field above it filters by name. A toggle `Find by key` listens for one key press and shows what that key does now.
- Changing: click the key (or press `Enter` on the row), the cell says `Press a key`, the next key press with its modifiers is the new key. `Esc` cancels, `Backspace` clears the key (the command has none). If another command has that key in the same context, the row says `Used by <name>` with `Replace` (the other loses its key) and `Cancel`. `Reset` on a changed row puts the default back; `Reset all` asks once.
- What may be a key: one press with modifiers, or a function key alone. Refused with a sentence: a letter, digit or punctuation with no modifier or only `Shift` (it would eat typing), and the keys text fields and pages need everywhere (`Ctrl+C`, `Ctrl+V`, `Ctrl+X`, `Ctrl+A`, `Ctrl+Z`, `Ctrl+Y`). Keys Windows keeps (`Alt+F4`, `Alt+Tab`, anything with the Windows key) are refused with a sentence that says Windows owns them. No two-step chords in this lane.
- Where it is kept: in the app's saved settings, only the commands that differ from the default, as the command's id and the key (or none). An unknown id is kept as it is (a newer build wrote it), a key the build cannot parse falls back to the default, an older build ignores the whole entry. Nothing is written until a key is changed.
- A change works at once, everywhere the key is shown or bound: the bindings, the menus, the palette, the Guide's shortcut text if it reads from the registry (if it is written by hand, leave it and note it).
- Keys that belong to one view (the board's tools, the file tree, the calendar) are listed under their view, read only, with one line saying they cannot be changed yet. Changing a command's key to one a view uses is allowed and warned about (`Also used inside Storyboard`).
- The registry stays the one place a command's default key is written; this lane adds the user's layer over it, and every place that asked the registry for a key now gets the user's.

### 3. What stays out

Importing key sets from other editors, chords, per-folder settings, a settings file the user edits by hand, moving settings into the workspace folder.

## Checking

- Tests: every setting that existed before still reads its saved value and default (a layout saved by the build you branched from loads identically, and an older build ignores the new entries); the key layer (changed, cleared, reset, unknown id kept, unparsable key ignored, conflict found per context, the refused keys); the filter of settings and of commands (Japanese and English); the pages' table against the settings that exist (a setting on no page fails a test).
- On screen, at most ten screenshots, `--fresh`, a scratch `--folder`, one app copy at a time, never the social section: each page once; the search with matches on two pages; Keys with a changed row; the conflict row; `Find by key`; the narrow form; the light theme; the dialog over a Browser pane (it must sit above the page). Changing a key cannot be shown by posting modified keys: prove the layer by tests, and show the effect on screen by launching with a state file of your own that already holds a changed key (the menu and the palette must show it).
- In the report: every row whose one-line description you wrote (the owner will read them); anything in today's Settings you found broken while moving it; what the owner should try first.
