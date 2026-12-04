# Lane `web-light`: pages that are not on screen cost as little as they can

Read `.lane/rules.md` first. This lane may change `crates/web-pane` and `crates/app`. No new crate, no network request from new code.

## Why

The owner, on 2026-12-04, looking at what the app runs: "これ開くと edge browser を使ってるって出てるが、どうにかできないのか？重くなるくね？"

What they saw is the system's WebView2 (the processes are named `msedgewebview2.exe`), which the app uses for every web page it shows. That will not change: the project's rule is to embed the system's WebView and not ship an engine of its own, and shipping one would make the app larger and no lighter. But the worry behind the question is right. With the Social section open the app held fourteen of those processes and about 1.2 GB, on a 16 GB machine that is often down to 2 GB free. The app's first promise is that it is light (`docs/map/README.md` section 2), and web pages are where its weight is.

Today a page that is not drawn is hidden, and after a while suspended (30 seconds for an SNS column, 300 for a Browser tab). Two things are missing: WebView2 can be told that a page should hold as little memory as it can, and nobody has measured what a hidden page costs before and after it is suspended, or how often suspending is refused.

Read first: `crates/web-pane/src/lifecycle.rs` with its tests (when a page is shown, hidden, suspended, resumed), `crates/web-pane/src/layer.rs`, in `crates/web-pane/src/native.rs` the code around `TrySuspend` and `Resume`, `crates/web-pane/src/settings.rs` (`suspend_after_secs`), `crates/app/src/shell/browser.rs` (where the columns get their shorter time), Microsoft's documentation of `ICoreWebView2_19::MemoryUsageTargetLevel` and of `TrySuspend` (when it refuses), and `crates/app/src/shell/log_view.rs` (the Log panel).

## What to build

### 1. Measure first

A script under `tools/dev/` (`web-memory.ps1`) that prints, for one running copy of the app named by its process id or its exe name, how many WebView2 processes belong to it and how much memory they hold (working set and private bytes), and nothing about any other program. It finds them by the `--webview-exe-name` and the user-data folder on their command lines, the way `tools/dev/stop-test-browsers.ps1` reads command lines. Use it for every number in your report.

Then one fixed scene to measure with, in your own copy: three pages that need no login and are as heavy as the real thing (a video site's front page, a short-video site's explore page, a public post's page on a social site), two of them hidden. Numbers: just after loading, after a minute hidden, after the suspend time has passed, after coming back.

### 2. Ask for less

- When a page stops being drawn, set its memory target to low at once (`MemoryUsageTargetLevel`), before any suspend timer; when it is shown again, set it back to normal before it paints. On a WebView2 too old to have the call, do nothing and do not fail.
- Keep the suspend as it is, and find out how often it is refused and why (a page playing sound, a page with something open): when `TrySuspend` fails, the page stays hidden with its low target and the app tries again later instead of giving up for good, if it gives up today. Write to the Log panel (not the status bar) one line when a page is suspended and one when a suspend was refused, without the page's address beyond its site.
- A page playing sound in a hidden column or tab: say what happens today (does the sound stop when it is suspended?) and keep that behaviour; do not decide here whether it should change.
- Nothing visible changes for a page that is on screen. Coming back to a page must be as quick as today and must not reload it: check scroll position, a half-typed text field and a paused video survive.

### 3. What stays out

Closing pages to free them entirely, a limit on how many pages may be alive, showing memory per column in the interface: each is a choice for the owner and gets a brief of its own if they ask. Changing the engine is not on the table.

## Checking

- Tests: the lifecycle with the new step (shown, hidden with low target, suspended, refused and retried, shown again with normal target), as the existing tests do it; the script's parsing of command lines against samples you write (a copy's processes are found, another app's are not).
- The numbers of part 1, before your change and after, in one table in the report. If the low target gives nothing measurable on this machine, say so plainly and keep the change only if it is free of side effects.
- On screen: `--fresh`, a scratch `--folder`, a `-Temp` of your own, one app copy at a time, no login anywhere, and close it as soon as you have your numbers. The owner's own copy of the app may be running with its pages: never measure, touch or close it (`app-live.exe`), and never count its processes as yours. At most six screenshots (the Log lines; coming back to a page with its state intact).
- Before you finish: no app copy of yours running, `pwsh tools/dev/stop-test-browsers.ps1` prints `No leftover test browsers.`, and no `msedgewebview2.exe` started for your copy remains.
- In the report: the table, what refuses to suspend and how often, and what you would do next if the owner wants the app lighter still (with what each would cost the user).
