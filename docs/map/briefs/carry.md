# Lane `carry`: drag what you see to where it goes next

Read `.lane/rules.md` first. This lane may change `crates/app` only. It needs the lanes `board2`, `clips`, `assets` and `posts` merged first: check that `crates/app/src/shell/` has the Clips, Asset Library and Post Draft views and that the board has image and card items. If one is missing, build only the rows of the table below that do not need it, and say which you left.

## Why

The product is a loop of stations (look, take, compose, ship) and its value is in the bridges between them. Today every bridge is "find the file again in the tree". The design is in `docs/map/features.md`, "運ぶ", and `docs/map/README.md` section 5. Read both, then how dragging works here: `crates/app/src/shell/tiles.rs` (`DraggedTab`, `TabPreview`, `drop_veil`, `drag_over`, `on_drop`) and `shell/section_row.rs` (`DraggedSection`).

## What to build

One payload type for everything that can be carried, in a module of its own (`crates/app/src/carry.rs`, pure, tested):

- what it is: a note, a clip, an asset (with its file kind), a post draft;
- where it is: its path inside the open folder;
- what a target does with it is decided by a pure function `accepts(target, payload) -> Option<Action>`, so the rule table is tested without a window.

Sources (each row gets a drag with a small preview chip: icon and name):

| Source | Carries |
|---|---|
| A file row in the file tree | a note, a clip (a Markdown file under `clips/`), an asset, a post (under `posts/` with `type: post`), by what the file is |
| A row in the Clips view | a clip |
| A tile in the Asset Library | an asset |
| A row in the Post Draft list, a chip in the Calendar | a post |

Targets (lit only while something they accept is over them):

| Target | Accepts | Does |
|---|---|---|
| The board | note, clip, image asset | places a card (note, clip) or an image at the drop point |
| A note's editor | note, clip, asset | inserts at the caret: a wikilink for a note or clip, `![](path)` for an image, `[name](path)` for other assets (paths encoded) |
| The Post Draft text | clip, asset | a clip inserts its quote and link; an asset is added to the draft's `assets:` list (see `docs/map/features.md`, "ここから下書き") |
| A day in the Calendar | post | sets its date |
| A pane's tab strip | note, asset | opens it in that pane (a note in a Notes pane, an asset in Preview) |

Rules:

- Nothing is moved or copied on disk: a drop places a reference.
- A drop on a target that does not accept the payload does nothing and shows nothing.
- Every drop has a way without dragging that does the same: the board's "Add note..." and "Add image..." pickers exist; add what is missing as a context-menu entry on the source (`Add to board`, `Insert into note`), acting on the focused board or note.
- Dragging a pane's tab keeps working exactly as before; the two kinds of drag never answer each other's targets.

Build it one row of the source table at a time, starting with the file tree, and one target at a time, starting with the board. After each pair, the tests pass and the drag works on screen.

## Checking

- Tests for the rule table (`accepts`) and for the text inserted into a note for each payload, including names with spaces, brackets and Japanese.
- On screen (at most eight screenshots; `post.ps1` has `drag:x1,y1,x2,y2`): a clip from the tree onto the board and the card it made; an image from the Asset Library onto the board; an asset onto a note and the line it inserted; a post onto a calendar day and its file after; a drag over a target that refuses it (nothing lit); the light theme.
