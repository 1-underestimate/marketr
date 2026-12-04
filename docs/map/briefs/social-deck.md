# Lane `social-deck`: one row over the SNS columns, where the tab is the column's header

Read `.lane/rules.md` first. This lane may change `crates/app` only. No new crate, no network, no change to a saved file's format except the one named in part 2.

## Why

The owner, trying the Social section on 2026-12-04: "とにかく使いづらい。タブが出てるところは何が何だかわからん。表示されてる tab と上のアイコンのタブを繋げるか改良してくれ。見づらいし使いづらい。"

What they were looking at: an SNS Columns pane with four columns (Threads, TikTok, YouTube, X), wide enough to show two. The pane has **two rows that name the same sites twice**. On top, a tab strip lists all four sites and lights one (X). Under it, each visible column has its own header: the site's name again, `Clip`, back, reload, home, `«`, `»`. So the strip says "X is the one showing" while the pane shows YouTube and X side by side; nothing ties a tab to the column under it; nothing says where Threads and TikTok went; and `«` `»` do not say what they do (they move the column in the order).

The fix is not decoration: remove the second row. **The tab is the column's header.**

Read first: `docs/map/design.md` (all of it: states, the steps for sizes, "on is grey, orange is only for here-now", the empty-screen pattern, the checklist in section 11), `crates/app/src/social.rs` (the list of columns, and `window`: which columns show), `crates/app/src/shell/social.rs`, in `crates/app/src/shell/browser.rs` the functions `social_tabs`, `social_columns` and `render_column_header`, in `crates/app/src/shell/tiles.rs` `render_tab_strip` and `render_add_column_button`, `crates/app/src/shell/strip_motion.rs`, and `crates/app/src/commands.rs` for the column commands that exist.

## What to build

### 1. The deck row

In an SNS Columns pane, the tab strip and the per-column headers become one row, drawn where the strip is now. The page of each column starts right under it (the pages gain the height of the old header).

The row is divided exactly as the columns under it are: one **cell** per visible column, as wide as its column and directly above it. Build the cells and the columns from the same flex rule so they cannot drift apart, and keep the hairline between two columns running up through the row.

A cell holds, left to right: the site's icon, the site's name (truncates; gone when the cell is too narrow for it), free space, Back, Reload (Stop while loading), Home, More (`⋯`), Close (`×`).

Columns that do not fit are **chips**: the site's icon alone, quiet. Chips for the columns left of the visible ones sit at the left end of the first cell; chips for the columns to the right sit at the right end of the last cell, followed by `+` (add a column) and whatever pane controls the strip carries today. Where a chip is tells where its column is. A chip grows to show the site's name while the pointer is on it (no tooltip: an overlay would open under the page).

States, by `design.md`: the selected column's cell carries the "here now" mark (the one place orange is used; a 2 px line along the cell's top edge, or what `design.md` prescribes for a selected tab if it differs). Other visible cells are plain "on". Chips are quiet. The selected column is the one the keys act on (`Ctrl+D`, reload, the column commands).

### 2. Which columns show

Today the visible run of columns starts at the selected one. That makes the row jump when a chip is clicked. Change it to the least movement:

- Clicking a chip brings its column into view by sliding the run as little as needed (a chip on the left becomes the first visible column, one on the right the last), and selects it.
- Clicking a cell, or clicking into a column's page, selects that column and moves nothing.
- The run is remembered as its first column, per pane, and saved with the layout the way the selected column is today. This is the one addition to the saved layout: a missing or out-of-range value falls back to what the code does now, an older build ignores it (check how `persist.rs` treats unknown keys and keep that true).

Keep this as pure functions in `social.rs` with tests: the run after "bring column i into view", after a column closes, after one is added, after the pane's width changes how many fit (1 to 6), with the selected one always inside the run.

### 3. What the controls do

- More (`⋯`) opens a menu through the app's own overlay path (the way the Browser's Extract menu opens over a page): `Clip page` (what the header's `Clip` button did; `Ctrl+D` shown beside it), `Move left`, `Move right`, `Reload`, `Close column`. The header's `Clip` button and the `«` `»` buttons are gone from the row. (Another lane, `post-clip`, puts a Clip button on each post inside the page; do not build that here.)
- Dragging a cell or a chip onto another reorders the columns (the drop that exists today for strip tabs).
- Every action in the row and the menu has a command in the registry (so it is in the palette and can carry a key): next column, previous column, move left, move right, close, add, clip page. Add the ones that are missing ("型 B" in `docs/map/build.md`); take no key that a view already uses.
- Narrow cells: under about 260 px Back, Reload and Home fold into the More menu; the name goes first, the icon stays. A pane 320×220 with one column must still show the icon, More and Close, and the chips of the others.
- No columns at all: the empty-screen pattern from `design.md` (one line that says what this view is for, and an `Add column` button), not the sentence that points at a `+` somewhere else.

The tab strips of other panes (Browser tabs, the pane tabs) do not change.

## Checking

- Tests: everything in part 2; which chips come before and after for every combination of count, fit and run; that the saved layout round-trips and that a layout saved by v0.3.50 loads as before.
- On screen, at most eight screenshots. The social sites are heavy and the owner is using this machine: launch with `--fresh` and a scratch `--folder`, give the copy a `-Temp` of its own, keep to four columns, close the copy as soon as you have what you need, and never run two copies at once. The pages will show their logged-out screens; that is enough to see the row. Show: four columns with two visible in the middle of the run (chips on both sides); after clicking a left chip; the More menu open over a page; a reorder by drag; one column in a narrow pane; 320×220; the light theme; no columns.
- Say in the report how the row now answers the owner's three complaints (what is this row, which tab belongs to which column, where are the others), and what you could not check.
