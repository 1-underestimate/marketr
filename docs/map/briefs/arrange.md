# Lane `arrange`: panes go side by side first, and the user can choose how they are arranged

Read `.lane/rules.md` first. This lane may change `crates/app` only. No new crate, no network, no change to the format of the saved layout (the pane tree is saved as it is today).

## Why

The owner, on 2026-12-04: "4 分割して 2x2 にすると正方形になってめちゃくちゃ見づらい。"

What they did: opened a fourth view in a section. What the app did: it splits whichever side of a pane is longer (`plan_split` in `crates/app/src/panes.rs`: side by side when the slot is at least as wide as tall, stacked otherwise). On a maximized window the first split gives two panes about 850 wide and 950 tall; each is now taller than wide, so the next split stacks it. Four views always end as a 2×2 grid of squares, even on a screen where four columns of 425 px would fit. Almost everything this app shows is read from top to bottom (a feed, a page, a note, a list), so a square is the worst shape it could pick. And the user cannot fix it: the only pane commands are New Tab and Close. There is no way to say "side by side" or to turn a split.

Two things are wrong, and both get fixed: the rule that picks the direction, and the missing control.

Read first: `docs/map/README.md` sections 2 to 5 (above all "手で操作しやすい": the user arranges, the app does not know better), `docs/map/design.md` (states, messages, the checklist in section 11), "型 B" in `docs/map/build.md` (a command), all of `crates/app/src/panes.rs` with its tests (the pane tree, `plan_split`, `split_target`, `open_in`, `place`, `new_tab`, `settle_pair`, `MIN_PANE_WIDTH`, `MIN_PANE_HEIGHT`, `MAX_PANES`), `crates/app/src/commands.rs`, `crates/app/src/shell/actions.rs`, `crates/app/src/shell/chrome.rs` (the status bar, which shows the section's name and how many panes it has), and how the split handles between panes resize them.

## What to build

### 1. The rule: side by side first

When a view opens by splitting (New Tab, opening a view from the rail or the palette, a link that opens beside), choose in this order, and keep it a pure function with tests:

1. Split the focused pane side by side, if both halves keep a comfortable width.
2. Otherwise split the widest pane of the section side by side, if both halves keep a comfortable width.
3. Otherwise stack: split the focused pane top and bottom if both halves keep the minimum height, otherwise the tallest pane.
4. Otherwise what the code does today when nothing fits (squeeze, replace the empty tab, refuse with its sentence). Do not change those.

"Comfortable width" depends on what the pane shows. Give `PaneKind` one more property, the narrowest width at which the view still reads well side by side: the minimum pane width for views read top to bottom (Browser, SNS Columns, Notes, Clips, Post Draft, Guide if it exists in your tree, the empty tab), and a larger value (start with 520 and adjust on screen) for views that need breadth (Storyboard, Content Calendar, Analytics, Asset Library, Convert / Compress). A split side by side is allowed when the pane that stays and the view that arrives each keep their own value.

What this must give, as tests: on a slot 1700×950, four reading views opened one after another end as four columns; on 1050×900 the first two sit side by side and the next two stack (there is no room for more columns, so the old result stands); a Calendar is never left narrower than its value by an automatic split; two panes still never end stacked across a wide window when one closes (`settle_pair` keeps working); every existing test in `panes.rs` either still passes or is changed with a comment that says which behaviour changed and why.

### 2. The control: Arrange

Three commands, in the registry (so in the palette), in the `Window` menu under a heading `Arrange`, and in a small menu that opens from the status bar's pane count (`Social · 4 panes`, which becomes a button):

- **Columns**: every pane of the section side by side, in reading order (left to right, then top to bottom, as they are now), equal widths.
- **Rows**: every pane stacked, equal heights.
- **Grid**: as close to equal rows and columns as the count allows, columns first (four panes: 2×2; three: two above one, or as the code finds most even; say which in a comment).

An explicit choice may go below the automatic minimum, because the user asked: down to a floor (start with 240 px wide and 160 px high per pane). Past the floor nothing changes and the status bar says why in one sentence that names the way out (`Four columns need a wider window. Widen it or close a pane.`). The menu marks the arrangement the section currently has, when it has exactly one of the three.

Two more, for one split at a time:

- **Turn Split**: the split that holds the focused pane turns (side by side becomes stacked, stacked becomes side by side), keeping its two sides and their share. Refused with a sentence when a side would fall under the floor.
- **Even Out**: every split of the section goes back to equal shares.

Arranging changes only the tree's shape: every pane keeps its view, its tab, its page and its scroll position; the focused pane stays focused; pages do not reload. Check this for a Browser pane and an SNS Columns pane in particular (their pages are native windows that move with the pane).

Keys: give `Columns`, `Rows` and `Grid` no key by default; give `Turn Split` one if a free one fits the app's habits (look at the registry and at every view's own keys first).

### 3. What stays as it is

Dragging the handle between two panes, dragging a pane's tab onto another pane, closing, the cap on panes, the saved layout's format. Dragging a pane to an edge of another to dock it there is not in this lane.

## Checking

- Tests, all pure: the rule of part 1 (the cases above and a sweep over slot sizes and kinds: the result never leaves a pane under the minimums when an alternative existed); each arrangement for 1 to 8 panes (reading order kept, shares equal, floor respected, refusal changes nothing); Turn Split and Even Out; that an arranged tree saves and loads through the existing layout code unchanged.
- On screen, at most eight screenshots, `--fresh`, a scratch `--folder`. Use light views for most of it (Notes, Clips, the empty tab) and exactly one Browser pane on a page that needs no login, to see that it survives being moved; do not open the social section (the owner is using this machine, memory is short, one app copy at a time). Show: four views opened in a row on a wide window (columns, not a grid); the same on a narrow window; the menu from the status bar; Columns, Rows and Grid applied to the same four panes; the refusal sentence; Turn Split; the light theme.
- In the report: the comfortable widths you ended with and why; anything the rule does that surprised you on screen; what you could not check.
