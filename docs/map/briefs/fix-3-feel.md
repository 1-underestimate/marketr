# Lane `fix3`: the app follows the hand

Read `.lane/rules.md` first. This lane may change `crates/app` only. Do not run it at the same time as `fix2`: both change `shell/notes.rs` and `shell/mod.rs`.

Code reviews found places where the app does not do what the hand expects. They are in `docs/research/2026-12-02_code_review.md`, sections B and E, with the place and the fix for each (line numbers are from v0.3.29; find the code by the function names). Read those sections, `docs/map/design.md` section 10, and the files each item names before you start.

Do the parts in order, one item at a time, with `cargo test -p app` green after each. If you run out of budget, stop at the end of a part.

## Part 1. Focus and input

1. **B1. The keyboard follows the orange frame.** One function gives the keyboard to what the focused pane shows (a note's editor, the board, else the pane itself), and it is called wherever the focused pane changes: a click on a pane, a pane closing, a section switch, a tile picked in the empty tab, a tab dropped. After closing a pane the user can type in the one that took its place without clicking. `Ctrl+S` saves the note the user is typing in.
2. **B4. A name being typed in the tree is kept.** A click outside the name field, or the field losing the focus, confirms the name (an empty or unchanged name cancels). Arrow keys work again once the field is gone.
3. **B14. Opening Settings or About closes the command palette first**, so overlays never stack in a way that closes the wrong one.
4. **B8. Saves that failed are tried again.** A note whose save failed retries by itself after 2, 5 and 10 seconds while it has unsaved text, and its bar says `Ctrl+S` saves now. "Save it here again" creates the folder if it is gone. A reload that fails keeps the text on screen and tries again at the next check instead of leaving the error.

## Part 2. Four small things a tiling app should have

Each is a command in the registry (`crates/app/src/commands.rs`: palette, Window menu, a free key), following how the existing commands are built.

5. **Focus the next and the previous pane** in reading order (`ctrl-alt-right` / `ctrl-alt-left` if free). The keyboard goes with it (item 1).
6. **Rename a section, and close one from its chip.** A right click on a chip opens a menu: `Rename...` (a small dialog with a name field; the name is checked for emptiness and length; saved with the layout, which already stores names) and `Close`. Closing a section that holds views asks first, as `Close Section` does.
7. **Reopen the tab that was closed last** (`ctrl-shift-t`): the view kind comes back in the active section; a Browser tab comes back with its address. Keep the last twenty.
8. **Maximize the focused pane and bring the layout back** (`ctrl-shift-m`, and a double click on a pane's tab): the pane fills the pane area; the same command restores the layout. It is not saved with the layout, and it ends when that pane closes.

## Part 3. The rest

9. **B15.** A saved window is brought inside the monitor it lands on (its title bar reachable, no larger than the monitor). A window minimized at quit keeps the maximized state it had.
10. **E2.** The layout is captured for saving only when something changed (a dirty flag set where the state changes, or skip the capture while panes or tabs are animating), not on every frame.
11. **E4.** The preview of a large plain text file (log, CSV) draws only the lines in view.
12. **B10.** The tree's expanded folders and selection are remembered per folder and restored when it opens (kept in the app's saved state, not in the workspace; follow the pattern in `docs/map/build.md`, "型 C").
13. **B11.** In the tree: Home, End, Page Up and Page Down move the selection; a right click on empty space offers New File, New Folder and Reveal for the root; a long Duplicate or Move to Recycle Bin shows that it is running and ignores a second press for the same path.
14. **B9.** A file already open in a Notes pane of the section is brought to the front instead of being opened a second time in another pane.

## Checking

- Tests for every pure part (reading-order focus, the closed-tabs list, section names, the dirty flag where it can be tested, window bounds against a monitor rectangle).
- On screen (at most eight screenshots): typing after closing a pane without a click (posted `type:` text lands in the remaining note); a name typed in the tree and confirmed by a click elsewhere; the chip menu and the rename dialog; a maximized pane and the restored layout; a reopened Browser tab. Keys with modifiers cannot be posted: run the commands with `--run <command id>` and list the keys as unchecked.
