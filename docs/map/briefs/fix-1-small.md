NOTE: read `.lane/rules.md` first. You work in a git worktree, and where the brief below says `target/ui-check/` use `.lane/` as the rules say (your exe copy is `.lane/app.exe`, screenshots in `.lane/shots/`, scratch folders in `.lane/scratch/`). Run cargo with the shared `CARGO_TARGET_DIR` the rules give. The review file the brief names is `docs/research/2026-12-02_code_review.md` in this folder.

You are the implementer for a batch of small fixes in the Rust/GPUI desktop app in this repository (`crates/app`, a little of `crates/web-pane` settings use). The coordinator (another session) reviews your work, checks it again on screen, and does every git step. Read this whole brief before you start.

# Where these come from

Eight code reviews were merged into `docs/research/2026-12-02_code_review.md`. Read that file's sections A, B, D and E for the items named below: each has the place and the fix. Line numbers there are from v0.3.29 and have moved; find the code by the function names. Read `CLAUDE.md` and section 6 of `memory/next_session.md` (how to check the screen) first.

This batch is the items that are small and sure. Do them in this order, one at a time, with `cargo test -p app` green after each. If one turns out not to be small, or the review was wrong about it, do not force it: leave it, and say why in the report.

# The fixes

1. **A1. Browser tabs that were never shown vanish from the saved layout.** `open_browser` in `crates/app/src/shell/browser.rs` removes a tab's start address from `start_urls` when it creates the view, but the view has no URL until it is first drawn, so `saved_pages` skips the tab and the next save drops it; its strip title also falls back to "New Tab". Keep the address until the page has one of its own (read it with `get`, let the existing clean-up drop it), so a restored tab that is never opened is still saved, and still shows its address as its title.
2. **A5. Renaming a note with a conflict overwrites the other program's change.** `NoteDoc::relocate` in `shell/notes.rs` clears `trouble` and saves. Clear only the "file is missing" trouble; a note that changed on disk keeps its bar after a rename.
3. **A7. A failed layout save is lost.** `write_pending` in `crates/app/src/store.rs` takes the pending state and only prints on failure. On failure keep it pending and try again after a pause (a few tries, spaced out); a flush at quit tries a few times too. Say it in the app's log where the code can reach it. Pure parts get tests (`store.rs` has tests with a temporary file).
4. **A12. A pane that is closing still acts as a pane for about 0.18 s.** In `shell/mod.rs` (`close_pane`, `finish_close`, `drop_on_pane`, `drop_on_section`) and `shell/tiles.rs`: when a pane starts to close, the focus moves at once to the pane that will take its place (so `Ctrl+W` twice closes two panes); a closing pane takes no drop and its tab starts no drag.
5. **A14. Closing a section drops its pages without asking.** `close_section` in `shell/mod.rs`: when the section holds anything but a lone empty tab, ask first with `overlays::confirm` (title, what will be closed, a button that names it). An empty section closes at once.
6. **B2. A new note does not take the keyboard.** After `Ctrl+N` (`new_note`) and after creating a note from a link (`create_linked_note`), the editor has the focus when the note has loaded, so the user can type at once.
7. **B3. A file made in the tree does not open.** `applied` in `shell/file_tree/mod.rs`: after New File creates a file (not a folder), emit `FileTreeEvent::OpenFile` for it.
8. **B16. Swapping two panes loses what moved with them.** `swap_browsers` in `shell/browser.rs` does not swap the `media` views, so a playing Preview starts again; and the strip motion's `seen` map (`shell/strip_motion.rs`) is not swapped, so each strip shows the other's tabs as ghosts. Swap both keys where the panes are swapped.
9. **D5. "File file."** `preview` in `crates/app/src/views.rs` builds "{kind} file. It is not played or shown here yet." and the kind `Other` is labelled "File". Give a file of an unknown kind its own sentence: `This kind of file is not shown here yet.`
10. **E6. Two maps only grow.** `social_room` and `chooser_columns` in `Shell` are never pruned. Drop the entries of panes that are gone where the other per-pane state is pruned (see `sync_split_states` and how it builds the live set).
11. **E3. Hidden SNS columns stay awake for five minutes.** In `open_browser`, a column's view gets a shorter time before WebView2 may suspend it while it is hidden (30 seconds; the default is `suspend_after_secs` in `crates/web-pane/src/settings.rs`, 300). Do not change the default in web-pane, only what the app asks for its columns. If you can, measure it: the total working set of the `msedgewebview2` processes of your test copy with the three default columns shown, and again one minute after switching to another section; give both numbers. If you cannot measure it, say so.

# Limits

- Change only files under `crates/app/`. Do not touch `crates/web-pane`, `crates/app-core`, `README.md`, `REQUIREMENTS.md`, `CLAUDE.md`, `docs/`, `memory/`, `site/`, `Promotion/` or the root `Cargo.toml`.
- No git commits, tags, branches or pushes, whatever `CLAUDE.md` says about pushing: the coordinator does all of that.
- Do not run `cargo fmt`. Match the style of the file you are in. No new dependencies.
- Edit files with the edit tools, not through a shell heredoc.
- Never start, stop or overwrite `target/debug/app-live.exe`: that is the copy the owner has open.
- Never write test files into `Dummy-project/`. For anything that creates files, make a scratch folder under `target/ui-check/` and open it with `--folder`.
- Keep each fix as small as it can be. No refactoring beyond what a fix needs.

# Checking your work

1. `cargo test -p app` passes and `cargo check -p app` shows no new warnings. Add a test wherever the fix has a part that can be tested without a window.
2. On screen, with a copy of the built exe under `target/ui-check/` driven by `tools/ui-check/post.ps1` (posted clicks only; never SendInput, SetCursorPos or SendKeys). At most six screenshots, prefix `fix1`:
   - **A1**: write a small state file in your scratch folder with a Browser pane that has three tabs (see `crates/app/src/persist.rs` and its tests for the shape, or save one from the app with `--state-file`), start the app on it with `--state-file`, wait, close it, start it again, and show that the file still lists the three addresses and the strip shows three named tabs.
   - **A14**: the confirmation before a section with views closes (`--run section.close`).
   - **B3**: a new file made from the tree's header button opens in a Notes pane.
   - **D5**: the Preview of a file of an unknown kind.
   - Whatever else the script can reach. Keys with modifiers cannot be posted; `--run <command id>` at launch runs a command instead.

# Report (short, plain text)

For each of the eleven: done or not, the files touched, what you changed in one or two lines, and how it was checked (test name, screenshot, or "read only"). Then the test result line, whether `cargo check` is clean, and the two memory numbers for E3 if you got them.
