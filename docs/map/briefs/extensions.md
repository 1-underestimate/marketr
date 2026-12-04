# Lane `extensions`: the user's own browser extensions in the app's browser

Read `.lane/rules.md` first. This lane may change `crates/web-pane` and `crates/app`. No new crate. No network request from new code.

## Why

The owner, on 2026-12-04: "X 見るときはこれを導入して。自分で作ったやつね。" They wrote a browser extension, X Score, that puts a score badge on every post of X's timeline (and can hide posts by score). It lives on their disk as an unpacked extension folder:

`C:\Users\Spla2\OneDrive\BACKUP\Downloads\x-score-extension-master\x-score-extension-master`

They read X inside this app, in an SNS column, where no extension runs. The app embeds the system's WebView2, which can load unpacked extensions into a profile. So the feature is not "X Score in the app": it is **the user can add an extension folder of their own, and it runs in the app's browser**. X Score is the first one and the one to prove it with. Nothing is bundled, nothing is downloaded, no store: the project's rule is that outside tools are the user's own, brought by the user (`CLAUDE.md`, "実装時の指針").

Because an extension can read and change every page in the profile it is loaded into, including pages the user is logged in to, this is a strong feature for people who know what they are doing. By the project's rule it lives inside **Developer mode** (off by default), which explains what can happen when it is turned on.

Read first: `CLAUDE.md` (the paragraph about Developer mode), `crates/app/src/developer.rs` and `crates/app/src/shell/developer.rs` (what Developer mode is today and how it explains itself), `crates/web-pane/src/profile.rs`, `settings.rs`, `native.rs` (how an environment and a profile are made, which profiles exist: the browsing one and the separate one for media files), `crates/app/src/shell/settings.rs` and "型 C" in `docs/map/build.md`, `crates/app/src/persist.rs`.

There is earlier work: the branch `origin/wip/extensions` (2026-11-29, about 3,400 lines, never reviewed, postponed by the owner, written for uBlock Origin against a much older tree) and the entries about extensions from that day in `memory/decisions.md`. Read both for what was learned: which WebView2 calls are needed, that the environment option for extensions must be set when the environment is created, what did and did not load, the screenshots under `docs/screenshots/2026-11-29_ext-*`. Do not merge that branch and do not carry over its scope (stores, uBlock, proxies): write this lane fresh against today's code.

Read the owner's extension itself (read only; never change it; never copy it into the repository): its `manifest.json` is Manifest V3, with a content script that runs in the page's main world at document start, another in the isolated world, a stylesheet, `storage`, and a popup page for its filter settings.

## What to build

### 1. Loading

- A list of extension folders, kept in the app's saved settings (paths only). At start-up, each folder that is switched on is loaded into the browsing profile (the one the Browser and the SNS columns use). The profile for media files never loads extensions. A `--fresh` launch loads none unless told to (see Checking).
- A folder is checked before it is loaded: it exists, it has a `manifest.json` that parses, and its name and version are read from it for the list. A folder that fails is shown in the list with the reason in plain words, and the app starts normally without it.
- What the user sees must be true: if turning the feature on, adding, removing or switching a folder only takes effect after the app or the page restarts, the list says so beside the change (`Takes effect after restart`), and offers the restart or the reload if the app can do it safely.
- If the WebView2 on this machine is too old for something the extension needs, say that, not nothing.

### 2. In Settings, inside Developer mode

- A group `Extensions`, present only while Developer mode is on. Turning Developer mode off unloads them (after the restart the list says is needed) but keeps the list.
- Before the first folder is added, a notice the user confirms once: an extension can read and change every page in this app's browser, including pages you are logged in to; the app does not check what an extension does; add only ones you wrote or trust; some sites' terms restrict tools that change their pages.
- The list: for each folder its name, version, the folder (shortened in the middle), a switch, `Remove` (removes it from the list; never deletes the folder), and `Open` when the extension has a popup or options page (see 3). `Add folder...` opens the system's folder chooser.
- Adding the same folder twice is refused with a sentence; a folder that has gone missing shows as missing and can be removed.

### 3. The popup

The app's browser has no toolbar for extension buttons. `Open` shows the extension's popup page (and its options page, if it has one) in a small Browser tab or a small window of the same profile, so its settings can be changed. If WebView2 cannot show a popup page this way, say so in the list instead of offering a button that does nothing.

### 4. What stays out

No store, no install from an address, no `.crx`, no updates, nothing bundled, no extension of the app's own. Nothing that makes the app's browser look like a different browser or a different person to a site: this lane loads the user's extensions and does nothing else to the browser.

## Checking

- Tests: the folder check (missing folder, missing or broken manifest, a name with odd characters, the same folder twice), the saved list round-trips, a layout saved by v0.3.50 loads as before and an older build ignores the new key, the list while Developer mode is off.
- A tiny extension of your own in the scratch folder (one content script that marks every page, and a popup page) to prove loading, switching off, removing and `Open` without depending on any site.
- Then the owner's extension, loaded from where it is: you have no X account and must not log in or make one, so open a public post's own page on x.com and see whether the badge appears there; if posts only get a badge on a timeline you cannot reach, say exactly what you could confirm (the scripts ran, the stylesheet is in the page, the popup opens and keeps a setting) and what only the owner can.
- On screen, at most eight screenshots, with `--fresh`, a scratch `--folder`, a `-Temp` of your own and one copy at a time (the owner is using this machine). For a `--fresh` launch to load an extension, add a launch argument that names a folder for that run only (it writes nothing to the saved settings). Show: Developer mode with the notice, the list with two folders, a folder that fails, the test extension's mark on a page, `Open`, the owner's extension on x.com, the light theme.
- At the top of the report: what the owner does to use X Score (turn on Developer mode, `Add folder...`, pick the folder, restart if needed), and what nobody has seen (a logged-in timeline with the badge, the filter hiding posts).
