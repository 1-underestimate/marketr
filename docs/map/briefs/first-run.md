# Lane `first-run`: no dead ends, one name for each thing

Read `.lane/rules.md` first. This lane may change `crates/app` only. It rewrites much of `crates/app/src/commands.rs` (titles and menus): do not run it at the same time as a lane that adds commands.

## Why

A review of the first-run experience and the wording found dead ends and words that disagree: `docs/research/2026-12-02_code_review.md`, section D. The rules for words and empty screens are `docs/map/design.md`, sections 7 to 9; the plan for this lane is `docs/map/features.md`, "初回と言葉". Read all three first, then `crates/app/src/commands.rs`, `views.rs`, `docks.rs`, and the places the review names.

Two things are **not** decided and are not for this lane: which views the default sections hold, and whether the navigation rail lists the views by default. Leave both as they are.

## What to build

### Part 1. No dead ends

1. Where the app says `Open a folder first.` and stops (creating a note, a file in the tree, clipping; find every place), it opens the folder picker instead and, once a folder is chosen, carries on with what the user asked for.
2. Empty screens follow the pattern (one sentence, one button): the Notes view with no note open gets `New note` and, with no folder, `Open folder...`; the Storyboard view with no folder gets `Open folder...`; the file tree with no folder says what a folder is for (`Notes, clips and boards are saved in the folder you open.`); the palette's note pickers with no folder say that a folder is needed.
3. A note too large to open offers `Open in the default app`, as the Preview does.
4. The `+` that adds an SNS column and the `DEV` mark in the status bar get tooltips.

### Part 2. One name for each thing

Apply the glossary in `docs/map/design.md` section 9 to every user-facing string:

- `Close Pane` becomes `Close Tab` everywhere; the status bar no longer counts panes.
- `Move to Trash` becomes `Move to Recycle Bin` on Windows (the notification already says Recycle Bin).
- `Toggle X` commands name what they will do: `Show File Tree` / `Hide File Tree`, and the same for the docks (called `Bottom Panel` and `Right Panel` on screen), the graph, edit or preview, the theme (`Use Light Theme` / `Use Dark Theme`), section tabs (`Stretch Section Tabs` / `Compact Section Tabs`), Developer mode. The registry already has a way to make a title follow state (`Labels`); extend it.
- Text written for the developers leaves the screen: `The name is tentative.`, `(not decided yet)`, `No feature calls these tools yet.`, and whatever else of that kind you find. `Not built yet. Each opens a sketch of the plan.` stays: it is true and for the user.
- Key names are not typed into sentences: build them from the command's key, so a changed key changes the text.

### Part 3. The menus

Rebuild the menu bar (`commands::menus`), every command still reachable from the palette:

- **File**: New Note, New File, New Folder | Open Folder..., Go to Note..., Search in Notes... | Save Note | Settings... | Quit
- **Edit**: Rename, Duplicate, Move to Recycle Bin | Copy Relative Path, Reveal in File Explorer
- **View**: Command Palette | one entry per **built** view (`PaneKind::is_built`), then a `Coming later` group with the sketches | Show/Hide File Tree, Expand/Collapse Navigation, Show/Hide Bottom Panel, Show/Hide Right Panel, the panels | Show Graph, Edit or Preview | the theme, the section tabs
- **Browser**: New Browser Tab, Clip Page (if the `clips` lane has landed) | the Add Column entries
- **Window**: New Tab, Close Tab, Next Tab, Previous Tab | the section commands
- **Help**: Developer mode (it is also in Settings), About

The Post and Board menus go. The tests that name the menus change with them; keep the tests that every menu holds each command once and has no stray separators.

### Part 4. Sketches say they are sketches

- The dock panels that are still sketches (see `crates/app/src/docks.rs` and `views::render_panel`) carry the `Sketch` mark, and lose text that looks like a working input (`Ask about the open note or board`). Add a way for a panel to say whether it is built, like `PaneKind::is_built`.
- `Ctrl+1` to `Ctrl+9` go to the built views first, in `OPENABLE` order, then to the sketches; the chooser's tiles show the new keys by themselves. Say in the report which keys moved.

## Checking

- The command tests pass with the new titles and menus; add tests for the titles that follow state.
- On screen (at most eight screenshots): each empty screen with its button, the folder picker opening from `New Note` with no folder (the picker is a system dialog: show that it opened, then close it), each menu opened, a sketch panel with its mark, the chooser with the keys, the light theme for one of them.
