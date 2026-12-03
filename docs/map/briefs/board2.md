# Lane `board2`: the drawing board grows up

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`. It owns the board: `crates/app-core/src/boards.rs` and `boards/`, `crates/app/src/board_io.rs`, `board_tools.rs`, `board_viewport.rs`, `crates/app/src/shell/board/` and `shell/storyboard.rs`. No other worker edits those.

Version 0.3.30 gave the Storyboard tab a board of our own: pen strokes and texts, select and move, an eraser, five colours, three widths, undo, pan and zoom, saved as `boards/storyboard.json` with a Markdown file beside it. Read all the files above and the "Storyboard" section of `README.md` before you start, and keep every rule the file format already has (unknown items kept as they are, a file that is not a board never written over, a newer version read-only, nothing created before there is something to save, stable output). New item types are additions to version 1: an older build keeps them as unknown items, so the version number does not change.

Do the parts in order; each ends with the tests green. If you run out of budget, stop at the end of a part.

## Part A. Shapes

- Tools for **rectangle (R)**, **ellipse (O)**, **line (L)** and **arrow (A)**: a drag draws one in the current colour and width; Shift keeps it square, round, or at steps of 45 degrees. A drag too small to be a shape makes nothing.
- A shape is outline only, plus a **fill** toggle next to the colours that fills new rectangles and ellipses with the colour at a low opacity.
- Shapes are items like the others: hit by their outline (and their inside when filled), selected, moved, erased, undone, saved (`"type": "rect" | "ellipse" | "line" | "arrow"` with what each needs). Pure parts and the file format get tests like the existing ones.

## Part B. Resizing

- One selected item that has a box (a rectangle, an ellipse, a text, an image, a line or arrow by its two ends) shows handles; dragging one resizes it (Shift keeps the proportions; an image always keeps them). A text changes its size, not its wording. Several selected items resize together as a group around their common box. One drag is one undo step.

## Part C. Images and notes on the board

- **Images**: a button in the tool bar opens a picker of the open folder's images (search by name; reuse what the folder listing offers), and the chosen file is placed on the board as an item that refers to it by its path inside the folder (`"type": "image", "path": "assets/a.png", "at": [x, y], "size": [w, h]`). The file is not copied or changed. A missing file shows a quiet tile with its path. Only images in view are loaded.
- If the file tree's rows can be dragged (look at `shell/file_tree/render.rs`; they could not at the time of writing), dropping an image file on the board places it. If they cannot, do not build dragging in the tree: say so.
- **Note cards**: the same picker for Markdown files places a card that shows the note's title and its first lines (a clip shows its site as well); a double click opens the note in a Notes pane (`Shell::open_file`). Stored as `"type": "card", "path": "clips/2026-12-02 Title.md", "at": [x, y]`. This is how a clipped page gets onto the board.

## Part D. More than one board

- A folder may hold several boards: every `boards/*.json` is one, named by its file name. A control at the left of the Storyboard tab strip shows the current board's name and lists the others, with `New board...` (asks for a name, checked like file names are) and `Rename...`. A new board is created on disk with its first item, as now.
- The text beside a board is `boards/<same name>.md`.
- Which board a pane shows is kept while the app runs and forgotten at restart (it opens `storyboard` first, else the first board by name). Saving it with the layout touches a file every worker edits: leave it and say so.
- Boards deleted or renamed outside the app are followed without losing unsaved work.

## Part E. If there is budget left

- Panning and zooming a board with many strokes rebuilds every visible path on each frame. Make it cheaper (for example keep each stroke's path built once per zoom level and translate it) and give the numbers before and after with the 500-stroke case the first version measured.
- `Ctrl+D` duplicates the selection, arrow keys nudge it, `Ctrl+C` / `Ctrl+V` copy and paste items inside the app.

## Checking on screen (at most ten screenshots)

In a scratch folder: each shape in a few colours and widths, a filled one, a resized selection, an image and a note card placed (make small PNGs and a couple of notes with a script), the board switcher with two boards, the light theme, a second launch showing everything back, and the saved JSON in the report. Keys with modifiers and the wheel cannot be posted: check them by tests and list them.
