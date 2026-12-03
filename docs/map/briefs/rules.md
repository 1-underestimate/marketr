# Rules for every worker (read before your brief)

You are one of several implementers working at the same time on "Marktr", a local-first Windows desktop app in Rust with GPUI: Markdown notes, an embedded browser, SNS columns, a drawing board, a file tree. The product's point is being light and easy to operate by hand. Files on disk (Markdown and JSON in the folder the user opens) are the source of truth. A coordinator reviews each worker's result, checks it on screen, merges it and does every git step.

## Your place

- You work in **your own git worktree**: the folder that holds this `.lane/` folder. Call it `<lane>`. It is a full copy of the repository on its own branch.
- Touch files only inside `<lane>`. The main tree is `C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor`; other workers have other folders under its `.worktrees\`. Never read from or write to another worker's folder, and never change a file of the main tree.
- Read `<lane>\CLAUDE.md` (the project's rules) first. Where it says pushing is allowed: not for you. **No git commands that change anything**: no commit, add, stash, checkout, branch, merge, reset, push. `git status` and `git diff` are fine.

## Building

- The build folder is shared, so the big dependencies are not rebuilt. Run **every** cargo command with this environment variable:
  `CARGO_TARGET_DIR=C:/Users/Spla2/minecraft_geek_hacking/GeekEd/AgentFarm/projects/Market-Editor/target`
  (bash: prefix the command with it; PowerShell: `$env:CARGO_TARGET_DIR = '...'` in the same call). A worker started with `tools/lane/run.ps1` has it set already.
- The plain way to run the checks and to get an app copy, with all of this taken care of (`<name>` is your lane's name, the last part of its folder):
  `pwsh tools/dev/check.ps1 -Lane <name>` runs `cargo test -p app-core`, `cargo test -p app` and `cargo check -p app` and prints only the result lines, warnings and failures;
  `pwsh tools/dev/build-copy.ps1 -Lane <name> -To <lane>/.lane` builds the app and copies `app.exe` there, checking the copy is your lane's own build.
- Your worktree has a `.cargo/config.toml` that `tools/lane/new.ps1` put there. It gives the three workspace crates a setting of this lane's own, so their build artifacts do not mix with other lanes' in the shared folder. Do not edit, delete or commit it. If it is missing, stop and say so: without it your build can silently use another lane's code.
- Builds of the workers wait for each other. `Blocking waiting for file lock on build directory` is normal: wait, do not kill it. Give cargo commands a long timeout (10 minutes).
- The built program `target/debug/app.exe` in that shared folder is replaced by whichever worker built last. So get your copy with `tools/dev/build-copy.ps1` (or build and copy in one command: `cargo build -p app && cp "$CARGO_TARGET_DIR/debug/app.exe" "<lane>/.lane/app.exe"`), and only ever run your copy.
- Never start, stop or overwrite `target/debug/app-live.exe` in the main tree: that is the copy the owner has open.
- Do not run `cargo fmt`. Match the style of the file you are in.
- New crates: only ones already in `Cargo.lock`. If you believe the task needs another, do not add it: say so in the report.

## Checking on screen

- Read section 6 of `<lane>\memory\next_session.md`. Drive your copy with `<lane>\tools\ui-check\post.ps1`: it posts clicks, drags (left and middle button), wheel turns and typed text to the app's own window. Never use SendInput, SetCursorPos or SendKeys, never touch the owner's mouse or keyboard. Keys with modifiers cannot be posted, nor Ctrl or Shift with the wheel (the app reads the real keyboard for those); the plain wheel (`wheel:x,y,delta`) and the sideways wheel (`hwheel:x,y,delta`) can; `--run <command id>` at launch runs a command instead, and what cannot be reached is checked by a test and listed as unchecked.
- Always launch with `--fresh` (no saved layout is read or written, browsers use a throwaway profile). The first section loads three social sites and costs over a gigabyte: unless your task is about them, launch with `--section 2` or `--run section.new` so they are never shown.
- `--fresh` keeps its throwaway browser profile in the temp folder under one fixed name, so two app copies that show web pages at the same time (yours and another lane's) cannot both start their browsers. If your check needs a real page, give your copy a temp folder of its own: `post.ps1 -Temp <lane>/.lane/tmp`.
- Always pass `--folder`: a debug build started without it opens the owner's `Dummy-project` (`post.ps1` adds an empty scratch folder when you forget, and says so). Arguments with spaces are quoted for you.
- Anything that creates files: use a folder under `<lane>\.lane\scratch\` and open it with `--folder`. Never write into `Dummy-project\` (the owner's own files; reading is fine).
- Screenshots go to `<lane>\.lane\shots\`. Read the ones you take. Keep within the number your brief allows.
- Close every app copy you started before you finish.
- A browser you start yourself for a check (a headless Edge for a page or a script) is yours to close, and killing the process you started does not close it: Edge hands the work to a second process and the first one exits. Close it through its debugging port (`Browser.close`), as `tools/ui-check/site-shot.mjs` does, and use that script instead of writing your own when it fits. Before you finish, run `pwsh tools/dev/stop-test-browsers.ps1`: it must say `No leftover test browsers.` for the profiles you made (twenty-four forgotten ones once took 14 GB of memory and 11 GB of disk from the owner's machine).

## Files many workers edit

`crates/app/src/panes.rs`, `ui.rs`, `commands.rs`, `views.rs`, `shell/mod.rs`, `shell/tiles.rs` and `crates/app-core/src/lib.rs` are edited by several workers at once and merged afterwards. Keep your edits there as small and as local as you can: add, do not rearrange; do not reformat or reorder what is there; put the new constants of your feature in `ui.rs` as one block under a comment that names the feature. Put everything else in new files of your own.

## What must never be built

- Nothing goes out to a social account unless the user pressed a button for it and confirmed what goes where and when. Sending is built only in the lanes whose brief says so (`publish`: through the user's own Postiz; `post-flow`: opening a platform's official composer with the text filled in). Outside those: no posting, no scheduling. Never, anywhere: driving a web page to post, automatic messages or replies. Not part of any lane here: anything that gets past a site's bot checks.
- No paid API, no API key of ours, no account, no telemetry, and no network request from new code except where a brief says so in so many words (the existing browser panes, and the `publish` lane's requests to the user's Postiz).
- No secrets in files.
- Nothing that deletes or overwrites a user's file except through the existing safe paths (`Workspace` in `crates/app-core`: confined to the open folder, no overwrite on create, trash instead of delete). A file the app cannot read is never written over.

## Ideas from other apps

Taking ideas and behaviour from open-source apps is welcome: name them in the report. Copy code only from projects under MIT, Apache-2.0 or BSD, and say what came from where; never from GPL, AGPL, LGPL or source-available projects (that includes Zed's own code). Writing it yourself is preferred.

## House style

- Pure logic goes in a plain module with tests that need no window (`crates/app-core` for what is about files, `crates/app/src/*.rs` beside the others for the rest); the GPUI view goes under `crates/app/src/shell/`.
- Every size, gap, radius and colour is a named constant in `crates/app/src/ui.rs` with a doc comment. No new colours where the theme has one; it must read in the dark and the light theme.
- User-facing text is English for now, short and plain; the product name is never a literal (`branding::APP_NAME`).
- The view marked built: `PaneKind::is_built` in `panes.rs` decides whether a view is a tile in the new-tab chooser and loses its `Sketch` mark. Flip it when your view works, with the test that names both lists.
- Before you report: `cargo test -p app-core` and `cargo test -p app` pass, `cargo check -p app` shows no new warnings (`pwsh tools/dev/check.ps1 -Lane <name>` runs all three).

## Report (short, plain text, in Japanese)

1. Files added and changed (mark the shared files listed above).
2. What the user can now do, as a short list.
3. Decisions the brief did not fix, one line each; ideas taken from other apps.
4. Test result lines; whether `cargo check` is clean.
5. Screenshots (paths) and what each showed; what you could not check on screen.
6. What is weak or unfinished, and where you stopped if you stopped early.
