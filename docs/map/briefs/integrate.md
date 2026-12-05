# Taking a finished lane into the main line

This is the brief for the one who integrates. Give it to the most capable model at hand: this is where bad work is stopped. One lane at a time; the main tree stays clean between lanes.

You are told which lane (`<name>`). The main tree is the repository root; the lane's worktree is `.worktrees/<name>/` on branch `lane/<name>`; its brief is `.worktrees/<name>/.lane/brief.md` (and `docs/map/briefs/`); the worker's report is given to you or is in `.worktrees/<name>/.lane/report.md`.

Read `docs/map/build.md` sections 3 to 7 and `docs/map/design.md` section 11 first. Then follow `build.md` section 6 exactly. In short:

1. **Read the report.** Note what it says was not done, not checked, or decided beyond the brief.
2. **Read the whole diff** (`git -C .worktrees/<name> status` and `diff`, and every new file) against the review points in `build.md` section 7. Data safety and the "never build" list come first.
3. **Run the tests and the build yourself** in the worktree, with `CARGO_TARGET_DIR` set to the main tree's `target` (`cargo test -p app-core`, `cargo test -p app`, `cargo check -p app`).
4. **Look at it yourself.** Read the worker's screenshots in `.lane/shots/`, then build, copy `app.exe` and drive the copy through the feature's main flow once with `tools/ui-check/post.ps1` (`--fresh`, a scratch folder, not the social section unless needed). Dark theme, light theme, a small pane.
5. **Decide.**
   - Something breaks a rule (loses data, overwrites a file it could not read, talks to the network, adds a dependency, fakes UI, crosses the "never build" list): do not merge. Write what is wrong, with file and line, to `.worktrees/<name>/.lane/review.md` and stop.
   - Small defects you can state exactly: fix them in the worktree yourself if each is a few lines; otherwise write them to `review.md` for the worker and stop.
   - Good: go on.
6. **Save the lane**: `git -C .worktrees/<name> add -A`, commit with a message that says what the lane does and why, `git push origin lane/<name>`.
7. **Merge** in the main tree: `git merge --no-ff lane/<name>`. Conflicts in the shared files are resolved by keeping both sides' additions (`build.md` section 5); if a conflict is about structure, abort the merge and stop with a note.
8. **Test and build the main tree**, and look once at the merged feature and at one older feature beside it.
9. **Update the documents**: `README.md` ("今の状態": what works now, how to use it, what is unchecked by hand), `memory/decisions.md` (what was decided, dated, with the reason), `docs/map/lanes.md` (the lane is merged), `docs/map/features.md` if the design changed.
10. **Release**: raise the version in the root `Cargo.toml` (last number), commit (`vX.Y.Z-beta: <what and why>`), tag the same number, push the branch and the tag. Commit messages carry no Co-Authored-By or other attribution lines (the owner's decision, 2026-12-05).
11. Do not touch `target/debug/app-live.exe` unless you are told the owner wants the new build now; then: close it gently (`CloseMainWindow`), copy, start.
12. Remove the worktree (`git worktree remove .worktrees/<name>`); keep the branch.

Report: merged or not and why; what you fixed yourself; conflicts and how you resolved them; test lines; what you saw on screen; what remains unchecked; the new version.
