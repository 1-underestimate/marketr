# Lane `devtools`: the workshop

Read `.lane/rules.md` first. This lane may change only `tools/`, `docs/map/build.md`, `docs/map/briefs/rules.md`, `docs/map/lanes.md` (section 5 only), `.gitignore`, and may add `rust-toolchain.toml` at the root. No Rust source changes.

## Why

This project is now built by many workers at once, each in its own git worktree ("lane"), and soon by several different tools (Claude Code, Grok, opencode, Codex) driven by whoever is coordinating. Today every step is typed by hand from `docs/map/build.md` section 5: making the worktree, copying the rules and the brief, writing the per-lane cargo config, starting the worker, saving its result, cleaning up. Each of those has already gone wrong once: two workers were started in one lane and overwrote each other; lanes picked up each other's compiled code until each got its own cargo setting; two app copies shared one throwaway browser profile; the disk lost 16 GB in an afternoon to build artifacts nobody removed. Make the steps into scripts that cannot be done wrong, in PowerShell 7 (this project is Windows only), and write them up.

Read `docs/map/build.md` (all of it) and `tools/ui-check/post.ps1` before you start.

## What to build

### `tools/lane/`

Every script: `-?` style help in a comment block at the top, clear errors, exit code 0 only on success, no interactive prompts, paths with spaces handled, never touches a lane other than the one named.

- **`new.ps1 -Name <lane> [-Brief <path>] [-From <ref>]`**: makes `.worktrees/<lane>` on branch `lane/<lane>` (from `main` unless told otherwise); makes `.lane/shots`, `.lane/scratch`, `.lane/tmp`; copies `docs/map/briefs/rules.md` to `.lane/rules.md` and the brief (default `docs/map/briefs/<lane>.md`) to `.lane/brief.md`; writes `.cargo/config.toml` with a `codegen-units` value for the three workspace crates that no other worktree uses and that is not 256 (read the others' files; start at 250 and go down); makes sure `.git/info/exclude` lists `.worktrees/`, `.lane/` and `.cargo/`; prints the lane's folder, the cargo setting it got, and the one line to give a worker. Refuses when the lane or the branch exists.
- **`run.ps1 -Name <lane> -Tool <claude|grok|opencode|codex> [-Model <id>]`**: starts one headless worker in the lane's folder with the one-line prompt (`Read .lane/rules.md, then .lane/brief.md, and carry out the brief from start to finish. Finish with the report the rules ask for.`), with `CARGO_TARGET_DIR` set to the main tree's `target` and `TEMP`/`TMP` set to the lane's `.lane/tmp`; its output goes to `.lane/worker.log`, its process id to `.lane/worker.pid`, its final message to `.lane/report.md` when the tool can print it. **Refuses when that lane already has a live worker** (the pid file names a running process). For each tool, read its own `--help` on this machine and build the command from what it really offers (headless or single-prompt mode, working folder, permission mode that allows edits and shell commands without prompts); a tool whose headless mode you cannot confirm here gets a clear "not supported yet" instead of a guess. Do not start any real worker to test this: test with a stand-in command (a script that waits and writes a line) behind a `-DryRun`/test switch, and say so.
- **`status.ps1`**: one table of every lane: branch, last commit, files not committed, commits ahead of `main`, merged into `main` or not, worker alive or not, and the size of its `.lane` folder; then the free space on the drive.
- **`save.ps1 -Name <lane> -Message <text> [-NoPush]`**: stages everything in the lane (the ignored folders stay out), commits with the message, pushes `lane/<lane>`. Refuses while the lane's worker is alive.
- **`done.ps1 -Name <lane> [-Force]`**: for a lane merged into `main` with nothing uncommitted: removes the worktree and its folders; keeps the branch. Refuses otherwise unless forced.
- **`clean-target.ps1 [-OlderThanHours <n>] [-Apply]`**: shows, and with `-Apply` removes, what in the shared `target` folder is safe to lose: incremental caches (`target/debug/incremental/*`) not written to for the given hours (default 6), and folders under `target/ui-check/` and `target/delegate/` older than a day. Prints the size before and after. Refuses to apply while any `cargo` or `rustc` process is running. Never touches `target/debug/app-live.exe` or anything outside `target`.

### `tools/dev/`

- **`check.ps1 [-Lane <name>]`**: runs `cargo test -p app-core`, `cargo test -p app` and `cargo check -p app` in the main tree or in a lane (with the shared target folder set for a lane), and prints only each result line and any warning or failure.
- **`build-copy.ps1 [-Lane <name>] -To <folder>`**: builds the app and copies `app.exe` to the folder in one go (the shared `app.exe` is replaced by whoever built last).

### `tools/ui-check/post.ps1`

Keep every existing step and flag working. Add:

- App arguments that contain spaces are quoted.
- `-Temp <folder>`: the app copy runs with `TEMP` and `TMP` set to it (its own throwaway browser profile).
- If the app arguments have no `--folder`, the script adds one pointing at an empty scratch folder and says so (a debug build started without it opens the owner's own `Dummy-project`).
- Steps `mdrag:x1,y1,x2,y2` (a drag with the middle button) and `wheel:x,y,delta[,ctrl|shift]` (a wheel message with the modifier flags in its wParam). Find out whether the app honours the posted modifier flag for the wheel (the drawing board zooms on Ctrl + wheel and scrolls sideways on Shift + wheel: `--run view.open.storyboard` in a scratch folder shows the zoom at the bottom left) and say what works. Everything stays posted to the app's own window: never SendInput, SetCursorPos, SendKeys, AttachThreadInput or anything else that reaches the owner's real mouse or keyboard.

### The toolchain

`rust-toolchain.toml` at the root naming the compiler this machine builds with today (`rustc --version`), so every tool builds with the same one.

### Writing it up

- `tools/README.md`: each script in two lines with an example.
- `docs/map/build.md` section 5 and 6: replace the hand-typed commands with the scripts (keep the explanation of why each thing is done). Add a short part "ディスクと眠り": the shared target grows by a few GB per lane and `clean-target.ps1` is how to shrink it; the PC must not sleep while workers run, and how to hold it awake without changing a setting.
- `docs/map/briefs/rules.md`: mention `tools/dev/check.ps1` and `build-copy.ps1` as the way to run the checks and to get an app copy.
- `docs/map/lanes.md` section 5: the commands to start a worker with each tool are now `tools/lane/run.ps1`.

## Checking

This lane is checked by running the scripts, not by screenshots (two at most, for the wheel finding).

- Make a throwaway lane with `new.ps1 -Name zz-test`, check everything it made, run `status.ps1`, change a file in it, `save.ps1 -NoPush`, try `done.ps1` (must refuse: not merged), `done.ps1 -Force`, and delete the branch `lane/zz-test`. That lane and that branch are the only things you may create, commit to or remove with git; never push them. Leave no trace.
- `clean-target.ps1` without `-Apply` only: show its output. Do not apply it: other workers are building.
- `run.ps1` with the stand-in only; try to start a second one in the same lane and show it refuses.
- `post.ps1`: run it once in the old way to show nothing broke, and once with `-Temp`, an argument with a space, and the new steps.
- Other workers and an integrator are active in the main tree and in other lanes right now: do not touch their folders, do not run git commands in the main tree other than the ones your scripts need for `zz-test`, and do not build more than you must.

Report (as your final message, in Japanese): the scripts and what each was tested with; what each tool's headless mode turned out to be and which are supported; the wheel finding; what you could not test; anything in `build.md` you found to be wrong.
