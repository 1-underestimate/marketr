# Lane `motion`: the file tree, the docks and rearranged panes glide instead of jumping

Read `.lane/rules.md` first. This lane may change `crates/app` only. No new crate, no network, no change to a saved file's format except the one setting named in part 4.

## Why

The owner, on 2026-12-04: "File tree を表示／しまうなどにスムーズなアニメーションつけてほしい。他にもヌルって入っていく感じで。"

Panes already slide when they open and close, and tabs ease in and out of their strip (`docs/map/design.md`, "動き": 200 ms in, 150 ms out, the easing `ui::settle`). But the parts of the window around the panes still jump: the file tree appears and vanishes in one frame and everything beside it snaps to a new width; so do the docks; and the new Arrange commands (Columns, Rows, Grid, Turn Split, Even Out) redraw every pane in its new place at once, so the eye loses which pane went where. The owner wants these to arrive the way panes do.

Motion in this app has one job: to show where a thing came from and where it went. It is never decoration, and it never makes the app wait.

Read first: `docs/map/design.md` (the "動き" part and the checklist in section 11), `docs/map/README.md` section 2 (the first promise is that the app is light), in `crates/app/src/shell/tiles.rs` every `with_animation` (how a pane's slot grows and shrinks, and what happens to a pane that holds a web page while it moves), `crates/app/src/shell/strip_motion.rs`, `ui::settle` and the `*_MS` constants in `crates/app/src/ui.rs`, `toggle_file_tree` and `toggle_dock` in `crates/app/src/shell/mod.rs`, `crates/app/src/shell/sidebar.rs`, `crates/app/src/shell/dock_view.rs` and `crates/app/src/docks.rs`, the Arrange code in `crates/app/src/panes.rs` and `crates/app/src/shell/` (merged as the lane `arrange`), and `crates/web-pane/src/layer.rs` (how a page's native window is placed, hidden and suspended).

## What to build

### 1. The rules, once

Write them into `docs/map/design.md` ("動き") and into one table of constants in `ui.rs`, and make every motion in this lane use them:

- A thing enters from the edge it lives on and leaves the way it came: the file tree from the left, the right dock from the right, the bottom dock from below, a pane from the split that made it.
- What it pushes aside moves with it, in the same frames: the panes narrow as the file tree widens. Nothing is covered and then uncovered.
- In 200 ms, out 150 ms, with `ui::settle`, as panes do now. Small things that only change place (a pane gliding to a new slot) may use the same or shorter; nothing is longer than 200 ms.
- The window answers during a motion. A second press while something is moving turns it around from where it is: it does not finish first, queue, or jump.
- Colour, hover and text do not animate (unchanged from the rule today).
- With animations switched off (part 4) everything happens in one frame, as today.

### 2. The file tree and the docks

- `Toggle File Tree` (the rail's button, the key, the palette): the tree's column grows from zero to its width and back, its content clipped as it goes, and the pane area takes the rest in step.
- The right dock and the bottom dock: the same, from their own edges.
- Dragging the tree's or a dock's edge to resize it stays immediate (it follows the hand).
- The first frame after start-up shows the saved layout as it is: nothing animates in at launch, and nothing animates while a saved layout is being restored or the window is being resized by its border.

### 3. Rearranged panes

After Columns, Rows, Grid, Turn Split or Even Out, each pane glides from where it was to where it now is, all together, in at most 200 ms. The pane ids already survive the rearrangement, so each pane's old and new rectangle are known. The focused pane's mark travels with it.

### 4. Pages are the hard part

A Browser pane or an SNS column is a native window of the system's WebView laid over the app's own drawing. Resizing it on every frame is slow and flickers, and this app's first promise is that it is light. Find out how pane opening handles this today and apply one rule everywhere in this lane; the default to start from:

- While something moves, a pane that holds a page keeps the page at one size (do not relayout the page per frame); the page takes its final size once, when the motion ends (the existing `PANE_SETTLE_MS` pause is for this). If that shows a gap or a jump at the end, try clipping or holding a snapshot (`web-pane` can capture a preview) and choose what looks right; say what you tried.
- No frame may show a black or white bar where a page will be, and no page may reload.
- Measure, do not guess: with one Browser pane open on a real page, toggling the file tree must not drop frames visibly on this machine. Log the frame times of a toggle in a debug build while you work and give the numbers in the report (remove the logging before you finish).

And the switch: follow the system. When Windows' "animation effects" setting is off (`SPI_GETCLIENTAREAANIMATION`), the app does not animate; read it at start-up through the `windows-sys` that is already a dependency (add only the feature that call needs; `Cargo.lock` gains no package). Add one setting, `Animations`: `Follow system` (default), `On`, `Off` ("型 C" in `docs/map/build.md`); it covers the pane and tab motion that exists today as well.

### 5. If there is budget left

In this order, each only if it can follow the rules above without new machinery: the left rail when it widens to show names; the Settings dialog and the command palette arriving (a short rise and fade, 120 ms; they may not delay the first key press); the status bar's Arrange menu. List what you did not do.

Not in this lane: the columns of the SNS deck sliding when a chip is pressed (they are pages), section switches, anything on hover.

## Checking

- Tests, pure: the progress of a motion from a start time (begin, middle, end, after the end); turning around mid-way keeps the current position and reaches the other end in proportion; the switch off gives the end state at once; the rectangles of a rearrangement interpolate without ever leaving the pane area.
- A screenshot cannot show motion. For each of the three motions (file tree, a dock, Columns from a grid) take a burst of frames (several screenshots a few tens of milliseconds apart from one `post.ps1` run, if it can; otherwise repeated runs with a wait before the shot) and check in them that positions change monotonically, that neighbours move in step, and that no frame shows a gap. Put the bursts in `.lane/shots/` in folders and describe each in one line; this is the one lane where more than eight images is right, but keep each burst under ten.
- The same three with one Browser pane open on a page that needs no login, and the frame-time numbers of part 4.
- The switch: `Off` gives single-frame changes; `Follow system` with the system setting as it is on this machine (do not change the owner's Windows settings to test the other value: test that branch as a pure function).
- `--fresh`, a scratch `--folder`, one app copy at a time, never the social section: the owner is using this machine and memory is short.
- At the top of the report, in plain words: motion can only be judged by eye, and nobody but the owner can do that. List the five things they should try first, and what you believe is weakest.
