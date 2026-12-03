# Lane `design-pass`: one set of rules for the whole look

Read `.lane/rules.md` first. This lane may change `crates/app` only. It touches almost every file under `crates/app/src/shell/`: **run it alone, after every other lane has been merged.**

## Why

The owner wants the finish of a company product: everything made from one set of rules. The rules are `docs/map/design.md`, sections 2 to 5. An audit of the code found where it departs from them: `docs/research/2026-12-02_code_review.md`, section C, with file and line for each (lines are from v0.3.29; the code has grown since, so search for the patterns, and apply the same rules to the views added after the audit: Clips, Asset Library, Post Draft, Calendar, Convert, the board's bars).

**Nothing but the look changes.** No behaviour, no wording, no layout structure, no renamed functions beyond what the helpers below need. If a change of look needs a change of behaviour, leave it and say so.

## What to build

Do the parts in order; after each, the tests pass and you look at the screens it touched.

### Part 1. Helpers in `ui.rs`

- `icon_button(id, icon)`: the one shape for an icon-only button (ghost, extra small, radius 8, muted at rest, normal text colour under the pointer). Callers add the tooltip and the click.
- `group_label(text, cx)`: the small heading (12, semibold, muted).
- A view heading with its one line of description (18 semibold, then 12 muted, 4 apart), replacing the two near-copies in `views.rs` and `shell/new_tab.rs`.
- Named steps for text (`TEXT_META` 12, `TEXT_UI` 13, `TEXT_BODY` 14, `TEXT_TITLE` 18), for spacing (`SPACE_2`, `SPACE_4`, `SPACE_6`, `SPACE_8`, `SPACE_12`, `SPACE_16`, `SPACE_24`) and for radius (`RADIUS_CONTROL` 8, `RADIUS_SURFACE` 10, `RADIUS_CARD` 12, `RADIUS_DIALOG` 14). Existing constants that mean the same thing become aliases of them (keep their names so other code compiles), and `PANEL_PADDING` 16.

### Part 2. Icon buttons

Replace every icon-only button with `icon_button` (the audit lists about fifteen places; find the rest). One strip no longer mixes three shapes. Pill stays only on chips and badges that hold text.

### Part 3. On, hover, pressed

- A switch that is on is the quiet fill with normal text, never orange: the Notes graph toggle, and any toggle the new views added. Orange stays for the focused pane, the current section, the current view in the rail (its light orange), the board's current tool (the same light orange as the rail), and primary buttons.
- Hover fills in two families: things with no fill at rest go to `list_hover` (rows) or `secondary` (buttons, tiles, chips); things with a fill at rest go to `secondary_hover`, then `secondary_active` when pressed. Bring the strays in line (the audit names them).
- Every clickable `div` has the pointer cursor.

### Part 4. Steps

- Radii: `NAV_ENTRY_RADIUS` to 8, `TOOL_CARD_RADIUS` to 10, the board's bar to 10, the literals in `views.rs` to constants. Leave `THEME_RADIUS` (it changes every library control): show in the report what the app looks like with 8 and with 10 in one screenshot each, and leave it at 10.
- Text: replace sizes that are one off from a step, and the dock tabs go to 13.
- Spacing: literals and `.gap_N()` / `.p_N()` helpers in the shell become the named steps; values off the scale (1, 7, 10, 14, 18, 20) move to the nearest step **except** the three the audit says to keep (`SECTION_ROW_PADDING_X`, `TREE_ROW_INSET`, `NOTE_PADDING_X` and its inset).
- The small misalignments: the tree's header text lines up with its rows' icons; the Log panel's content does not shift when its first entry arrives.

## Checking

- `cargo test -p app` passes (the tests in `ui.rs` that tie constants together still hold; fix the ones whose numbers you moved on purpose, and say which).
- On screen: before you change anything, take the "before" set: the first section, the Story section, an empty tab, Settings, the file tree with a folder, the bottom dock, the board, each new view, in the dark theme, and the first three in the light theme. After each part, the same shots. At most thirty screenshots in total. The report pairs before and after for the six that changed most and names anything that looks worse.
