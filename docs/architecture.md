# Architecture

**English** | [日本語](architecture.ja.md)

How the code is divided and how data flows. A page for someone reading this repository for the first time, to see the whole in ten minutes. How to build things in detail is in [`map/build.md`](map/build.md) and the rules of the look are in [`map/design.md`](map/design.md) (both in Japanese).

[Documentation home](README.md) · [CONTRIBUTING](../CONTRIBUTING.md)

**Contents**

- [At a glance](#at-a-glance)
- [What is in the repository](#what-is-in-the-repository)
- [Three crates](#three-crates)
- [`app-core`: files and what is in them](#app-core-files-and-what-is-in-them)
- [`app`: the application](#app-the-application)
- [`web-pane`: the embedded browser](#web-pane-the-embedded-browser)
- [How data flows](#how-data-flows)
- [Threads](#threads)
- [The rules of the design](#the-rules-of-the-design)
- [Where to start when adding something](#where-to-start-when-adding-something)
- [Tests and checking on screen](#tests-and-checking-on-screen)

## At a glance

Marktr is a native app written in Rust. The screen is drawn with [GPUI](https://www.gpui.rs/) (the rendering foundation Zed uses), through `gpui-kit`. Only where the web is needed (the browser, the social columns, showing video, audio and PDFs) is the system's WebView2 embedded in a pane.

```mermaid
flowchart LR
  subgraph APP["crates/app (the application)"]
    SHELL["shell/<br>the screen (GPUI views)"]
    LOGIC["src/*.rs<br>pure logic"]
  end
  CORE["crates/app-core<br>files and the logic of their contents"]
  WEB["crates/web-pane<br>the embedded browser"]
  FOLDER[("the folder you open<br>Markdown / JSON")]
  STATE[("state.json<br>the layout")]
  PROFILE[("the browser's<br>profile")]
  NET(("the web"))
  CRED[("Windows Credential<br>Manager")]
  POSTIZ(("the user's<br>Postiz"))

  SHELL --> LOGIC
  SHELL --> CORE
  SHELL --> WEB
  LOGIC --> CORE
  CORE --> FOLDER
  LOGIC --> STATE
  WEB --> PROFILE
  WEB --> NET
  LOGIC -. "publish/: only on a press" .-> POSTIZ
  LOGIC --> CRED
```

How to read it:

- **Only `app-core` touches files.** It never leaves the folder that was opened.
- **Two parts talk to the network.** `web-pane`, only to show a page the user opened; and `app`'s `publish/http.rs`, only to the user's own Postiz and only when the user presses a button for it (and, to send a post, confirms what goes where and when).
- **`app` has two layers.** Pure logic that can be tested without a window (`src/*.rs`), and thin views that put it on screen (`src/shell/`).

## What is in the repository

```
marketr/
├─ crates/
│   ├─ app/            the application (the executable `app`)
│   ├─ app-core/       reading and writing files; the logic of notes, clips, posts and boards
│   └─ web-pane/       the part that embeds WebView2 in a GPUI pane
├─ docs/
│   ├─ guide/          for people who use it (getting started, usage, keys, files)
│   ├─ architecture.md this page
│   ├─ map/            the map for people who build it (direction, look, how to build, feature designs, briefs)
│   ├─ research/       research notes
│   └─ screenshots/    a record of the screen
├─ site/               the website (a static page with no build step)
├─ tools/ui-check/     scripts that drive the real screen to check it
├─ memory/             what was decided (decisions.md) and the handover (next_session.md)
├─ spikes/             experiments (checking how to embed a WebView)
├─ README.md           the state today: what works
├─ REQUIREMENTS.md     requirements
├─ CONTRIBUTING.md     for people joining the work
└─ CLAUDE.md / AGENTS.md   rules for AI workers
```

`Dummy-project/` (a folder for trying things) and `refs/` (other projects kept for reading) are not in Git.

## Three crates

| Crate | What it does | What it keeps to |
|---|---|---|
| [`crates/app-core`](../crates/app-core) | Reading and writing files, and the pure logic of their contents | Knows nothing of GPUI. Testable without a window. Never leaves the opened folder |
| [`crates/web-pane`](../crates/web-pane) | The embedded browser (WebView2) | Holds the safety rules between a page and the app. The app uses it on Windows only |
| [`crates/app`](../crates/app) | The application: the shell, the views, commands, saving | Values of the look come only from `src/ui.rs`, the product's name only from `src/branding.rs` |

Dependencies go one way: `app` → `app-core`, `app` → `web-pane`. `app-core` and `web-pane` do not know each other.

Outside crates are kept few. The main ones: `gpui-kit` for drawing, `notify` for watching files, `ignore` for ignore rules, `trash` for the Recycle Bin, `lb-wry` and `webview2-com` for the WebView, `serde_json` for JSON, `windows-sys` for Windows' own HTTP client (WinHTTP), the Credential Manager and the Job Object that ends ffmpeg with the app. All are under permissive licences (MIT, Apache-2.0 or CC0). The size and encoder rules of Convert / Compress are ported from Flect (Apache-2.0); those four files keep that licence and its notice ([THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)). ffmpeg itself is not part of the app: it runs the one the user installed.

## `app-core`: files and what is in them

| File | What is in it |
|---|---|
| `workspace.rs` | `Workspace`: the opened folder. Listing, creating, renaming, moving, duplicating, the Recycle Bin, watching. All confined to the folder |
| `text_file.rs` | Reads and writes text keeping its encoding and line endings. A `FileStamp` checks "has it changed since I last saw it" before a file is replaced |
| `path.rs`, `name.rs`, `rules.rs` | Paths relative to the folder (`RelPath`), checking names, the rules for what the tree dims |
| `watch.rs` | Watching the disk for changes |
| `notes/` | Parsing notes (frontmatter, `[[links]]`), the index (links, backlinks, tags), search, the graph |
| `clips.rs` | Clips: cleaning the address, writing to Markdown and reading back, saving without replacing. `clips/post.rs`: one post from a social site's page as a clip note with `author:` and `posted:` (what the page's Clip button sent, read strictly where it matters: the address must be a post on X; size limits on the whole and every field), and finding a clip of the same post so it is saved once |
| `extract.rs`, `extract/` | Page extracts: reading the page script's JSON leniently and writing it as Markdown (the article, links, tables, picked items) with the clips' escaping and address cleaning, cut at 1 MB; saved as a clip with `extract:` |
| `boards.rs`, `boards/` | Boards: items, hit testing, the undo history, the JSON format |
| `posts.rs`, `posts/` | Posts (Markdown in `posts/`): the base text and a version per platform, the first replies, campaign, files and source, writing back only what changed, how each platform counts characters. `links.rs` (share marks in links, campaign tags), `compose.rs` (each platform's own page for writing a post, in one table), `checks.rs` (what to look at before a post goes out), `review.rs` (the file Ask for review writes to `exports/review/`), `sent.rs` (where a post went: `scheduled:` and `postiz:`, written only after Postiz accepted it) |

What lives here is the file formats themselves. For the formats, read [Folders and files](guide/files.md).

## `app`: the application

### Pure logic (`crates/app/src/*.rs`)

| File | What is in it |
|---|---|
| `panes.rs`, `panes/arrange.rs` | `PaneKind` (the kinds of view: id, name, icon, description, whether it works yet, the width it reads well at beside another view) and `PaneTree` (the tree of the tiled layout). Where a new pane goes (`plan`: side by side first, each view keeping its comfortable width, then stacked, then side by side down to the minimum), and the arrangements chosen by hand (Columns, Rows, Grid, Turn Split, Even Out), which change only the tree's shape and the splits' shares, never a pane's id |
| `sections.rs`, `tabs.rs`, `docks.rs`, `nav.rs` | Sections, tabs inside a pane, panels, the navigation rail |
| `commands.rs` | **The registry of commands.** Menus, keys and the command palette are all made from it |
| `ui.rs` | **The values of the look.** Sizes, gaps, corner radii, colours, durations of motion |
| `branding.rs` | The product's name, version and identifiers |
| `persist.rs`, `store.rs` | The shape of the saved layout (lenient when read, stable when written) and reading and writing `state.json` |
| `start.rs` | Start-up arguments (`--fresh`, `--folder`, `--run` and so on) |
| `note_io.rs` | The thread that writes notes (`NoteWriter`) |
| `tree_model.rs`, `tree_io.rs` | The file tree's state, and its exchange with the disk |
| `board_tools.rs`, `board_viewport.rs`, `board_io.rs`, `board_outline.rs`, `board_cards.rs` | The state machine of the board's tools (shapes, handles), what is in view, reading and writing and several boards, the cached outlines of strokes, what a note card shows |
| `clip_io.rs`, `clip_list.rs` | Saving clips (and posts clipped from their own button, once each), and the list in Clips |
| `extract_io.rs` | Saving a page extract as a clip note, and what the status bar and the Log say about it |
| `asset_library.rs`, `thumbnail.rs` | Listing, searching and sorting assets; shrinking thumbnails and holding them. The limits for decoding a picture (a board's images go through here too) |
| `post_plan.rs` | What Post Draft and Content Calendar show: the table of platforms, search, how a day and a count read, how many posts fit in a day of the calendar |
| `post_flow.rs` | A post's way out: the folder's campaigns and the campaign filter, the sentences for share marks and findings, what the status bar says after a platform's page opens, when a post asks first before it goes out |
| `publish.rs`, `publish/` | Posting through the user's own Postiz: what goes to which channel with which platform settings (a privacy setting is never guessed), the time on the user's clock, the hourly limit counted here, the confirmation's list, sending, unscheduling, moving and the state of posts, all against a `Postiz` trait (tests use a fake). `api.rs` (the public API's requests and answers as types), `http.rs` (WinHTTP: HTTPS only but to this machine, time and size limits, no redirect followed, the key only in `Authorization`), `key.rs` (the address and key in the Credential Manager; in memory for `--fresh` and `--state-file`) |
| `convert.rs`, `convert_size.rs`, `convert_encoder.rs`, `convert_run.rs`, `tied_child.rs` | Convert / Compress: the presets, what ffprobe says, the plan for a file and a target, the exact ffmpeg arguments of each try (a list, never a shell; metadata left behind), the output's free name in `exports/`, ffmpeg's progress lines and the queue (`convert.rs`); fitting a size: rates, picture size and frame rate, the order of tries (`convert_size.rs`); which H.264 encoder, a GPU's or the CPU's (`convert_encoder.rs`). The size and encoder rules are ported from Flect. `convert_run.rs` runs the user's ffprobe and ffmpeg (an `.exe` found on the `PATH`) in a scratch folder of the job's own in `exports/`, cancels them and moves the kept try in under a free name; `tied_child.rs` puts each child in a Job Object so it ends with the app |
| `extensions.rs` | The user's own extension folders (Developer mode): the saved list (paths and switches only), the same folder twice refused, what each row says (only what the browser read back), when the browser starts with extensions (Developer mode on and a folder switched on), finding the folder that holds `manifest.json` |
| `social.rs`, `viewer.rs` | The table of social sites and which columns a pane shows (its run, the chips on each side, what a cell keeps when narrow), telling kinds of file apart |
| `fuzzy.rs`, `graph_layout.rs`, `applog.rs` | Fuzzy matching, laying out the graph, the log |

### The screen (`crates/app/src/shell/`)

| File | What is in it |
|---|---|
| `mod.rs` | `Shell`: the state of the whole, and assembling the screen |
| `actions.rs` | Running commands (`Shell::run`), binding keys, the menus |
| `chrome.rs`, `nav_rail.rs`, `sidebar.rs`, `section_row.rs`, `dock_view.rs` | Title bar and status bar, the navigation rail, the tree's frame, the row of sections, the panels |
| `arrange.rs` | Arranging on screen: runs Columns, Rows, Grid, Turn Split and Even Out on the active section, gives the changed splits their sizes, says in the status bar why a choice was refused, and the status bar's pane count, the button that opens the Arrange menu |
| `tiles.rs` | A pane's card, the tab strip, dragging and where things can be dropped. Where a view's content is chosen by kind (`render_pane`) |
| `new_tab.rs`, `settings.rs`, `overlays.rs` | The chooser of a new tab, Settings, the palette, dialogs and notifications |
| `file_tree/`, `notes.rs`, `index.rs`, `graph_view.rs` | The tree, notes, the index of notes, the graph |
| `browser.rs`, `social.rs`, `social_deck.rs` | The browser and the social columns (the side that uses `web-pane`). `social_deck.rs` draws the one row on top of an SNS Columns pane, where each column's header is its tab, and its More menu |
| `board/`, `storyboard.rs` | The board you draw on, and the Storyboard tab |
| `clips.rs`, `asset_library.rs` | The Clips and Asset Library views |
| `converter.rs` | Convert / Compress and the Convert Queue panel: the chosen files, the targets, the queue (one job at a time on a thread of its own) |
| `post_draft.rs`, `post_doc.rs`, `post_doc/flow.rs`, `calendar.rs` | Post Draft (the list, and the one post that is open, with its way out: campaign, files, replies, links, checks, the rows that take it out by hand, review, Plan again) and Content Calendar |
| `publish.rs`, `publish_view.rs` | Posting through Postiz on screen: the shared state (`Publishing`, a global), what Post now, Schedule..., Unschedule, Refresh and a calendar move do, the Postiz row of a post, the confirmation, the schedule form, Settings → Posting |
| `extensions.rs`, `extension_page.rs` | The Extensions group of Settings (only while Developer mode is on): the notice before the first folder, adding, switching, Remove (asks first), Reload Pages, telling the browsing profile what to load; an extension's popup or options page in a small window of its own |
| `saving.rs` | Saving the layout |

## `web-pane`: the embedded browser

The part that puts a WebView2 into a fixed rectangle inside a GPUI pane. It has the toolbar (address bar, back, reload, Clip, Extract), profiles, and the management of a page's lifetime.

Good to know:

- **A WebView is a separate window laid over the app's own drawing.** So while a notification or a dialog is showing, the page is replaced by a still picture of itself (otherwise the page would cover the dialog). This is why good news is not announced with a notification.
- **Strings that come from a page are not trusted.** A title, selected text and an address are made harmless before they go into a file name or a note.
- **Extract runs fixed scripts that only read** (`src/extract/*.js`), in the page the user is looking at and only when asked. They change nothing in the page, request nothing, and take no cookies or storage. Their answer is JSON with a size cap applied in the page and again in Rust, and it is handled as data. Pick similar items waits for the user's click, so it runs through the DevTools protocol's `Runtime.evaluate` (the one method called); pages still cannot send messages to the app.
- **A Clip button on every post of X** (`src/post_clip.rs`, the page script in `src/post_clip/`: `core.js` for what every site shares, one adapter per site such as `x.js`, `start.js` to begin). The script is added to new documents of x.com and twitter.com only, and only while the setting is on, through the DevTools protocol (`Page.addScriptToEvaluateOnNewDocument`) in an isolated world of its own: it sees the page's elements, the page's scripts see none of its code. It only reads its post and adds one button per post in a closed shadow root. A press goes back through a binding exposed to that one world (`Runtime.addBinding` with the world's context, after the document has loaded), so the page's own scripts cannot call it; only a trusted click on the button sends, once per press, and the host answers in the same world. The Page domain is enabled the first time the script is added, not before; the Runtime domain is not enabled. What arrives is JSON with a size cap in the page and in Rust, a flood limit, and is read as data by app-core. A known, accepted limit: the page could draw something over the button that lets a click through (see `memory/decisions.md`, 2026-12-04).
- **Preview** (video, audio, PDF) is shown with the same part, but it can show only files of the open folder, is not connected to the network and runs no scripts.
- **The profile** (logins and cookies) is kept in a place that belongs to this app alone. Started with `--fresh`, the app uses a throwaway profile.
- **The user's own extensions** (`src/extension.rs` for the rules, `src/ext_native.rs` for the WebView2 calls) load only into the browsing profile (Browser tabs and SNS columns), only while Developer mode is on and a listed folder is switched on. Whether a browser runs extensions is fixed when its environment is created (WebView2's `AreBrowserExtensionsEnabled`), so a change of that needs a restart; otherwise the browser starts exactly as without the feature. Each folder's manifest is checked off the UI thread before WebView2 is asked; every state shown is the one read back from WebView2 after a change (an extension added again reports itself on while it stays off). The profile for previews of local files never runs extensions, and a view of local files refuses a profile that does. An extension's own pages open only in the small window made for that extension; every other view refuses `chrome-extension://` addresses. A `--fresh` run loads none unless `--extension <folder>` names one for that run.

## How data flows

### From typing a note to the disk

```mermaid
sequenceDiagram
  participant U as Person
  participant V as Notes view<br>(shell/notes.rs)
  participant W as NoteWriter<br>(its own thread)
  participant C as app-core<br>(text_file.rs)
  participant D as Disk
  U->>V: types
  Note over V: waits 0.8 s after the last key
  V->>W: write this note
  W->>C: write_text(path, text, stamp last seen)
  C->>D: write a temporary file, then replace
  W-->>V: written (or why not)
  Note over V: updates the index, backlinks and the graph
```

If another program changed the file first, the stamp last seen (`FileStamp`) does not match: nothing is written, and the screen shows a strip asking which one to keep. Changes made by other programs are reported by the watcher (`watch.rs`).

### From pressing Clip to a file

```mermaid
sequenceDiagram
  participant P as Page<br>(WebView2)
  participant B as web-pane
  participant S as Shell<br>(shell/browser.rs)
  participant C as app-core<br>(clips.rs)
  participant D as Disk
  P->>B: selected text, title, address
  B->>S: what the clip is made of
  S->>C: make a Clip (clean the address, make the text harmless)
  C->>D: clips/date title.md (a file of that name is not replaced)
  S-->>S: five seconds in the status bar, one line in the Log
```

Extract goes the same way. web-pane runs the chosen read-only script in the page and hands its JSON on with the address and title as the user saw them; `extract_io.rs` turns it into an `Extract` (app-core `extract.rs`) on another thread and saves it in `clips/` the way a clip is saved. The note then opens beside the page. When the page has nothing of that kind, or did not load, nothing is written.

A post's own Clip button goes the same way from the other end: the press arrives in web-pane as a call of the binding (`BrowserEvent::PostPressed`); `clip_io.rs` reads it into a `PostClip` (app-core `clips/post.rs`) and, on another thread, saves it in `clips/` unless a clip of that post is there already; the button is told what came of it and the status bar says it.

### The layout of the screen

Sections, panes, sizes, open tabs and the rest are written to `state.json` about 0.2 seconds after a change, on another thread (a temporary file, then a replace). Reading never fails: if the file is damaged, only the damaged part goes back to the default and the app starts. A part an older build does not know (such as `social_runs`, where each SNS Columns pane's row starts) is passed over when it reads the file.

## Threads

The UI thread touches neither the disk nor heavy computation.

| Work | Where |
|---|---|
| Drawing, input, updating state | The UI thread |
| Listing the tree; creating, renaming, the Recycle Bin; watching | In the background |
| Reading and writing notes | `NoteWriter`'s own thread (one thing after another) |
| Saving the layout | Another thread |
| Scanning for assets, shrinking thumbnails (two at a time) | Another thread, only while the pane is showing |
| Showing pages | WebView2's own processes |
| Requests to Postiz, reading and writing its key | In the background, one at a time, only after a press |
| Looking ffmpeg up, ffprobe, a conversion | In the background; a conversion runs ffmpeg as a child process on a thread of its own, one job at a time |

When background work comes back, it is applied only after checking that the screen is still looking at the same thing (so the listing of the previous folder never shows up after you switched folders).

## The rules of the design

In short, these seven. The reasons and the models to copy are in [`map/build.md`](map/build.md).

1. **Logic stays outside the window.** Pure logic goes in ordinary modules with tests; views stay thin.
2. **One place for each value.** Sizes and colours in `ui.rs`, the name in `branding.rs`, commands and keys in `commands.rs`.
3. **Files are the truth.** The state inside the app can be rebuilt from the files. The index lives in memory and is built each time a folder is opened.
4. **Never damage the user's files.** No overwriting, the Recycle Bin instead of deletion, what cannot be read is left alone, unknown items are written back and not dropped.
5. **Draw only what is in view.** Long lists (the tree, Clips, assets) draw only the rows on screen.
6. **An id never changes.** A view's `id` and a command's `id` are in saved layouts, so once chosen they stay.
7. **No talking to the network unasked.** Two things do: the browser showing a page the user opened, and posting through the user's own Postiz, which hands over only what the user pressed and confirmed (nothing at start-up, on a timer or in the background). The key lives in Windows' Credential Manager, never in a file or the Log. Outside programs are called only if the user installed them.

## Where to start when adding something

| To add | Touch | Model |
|---|---|---|
| A command (something in a menu, on a key, in the palette) | Register it in `commands.rs`, run it in `shell/actions.rs` | Pattern B in `map/build.md` |
| A view | `PaneKind` in `panes.rs`, `shell/<name>.rs`, `render_pane` in `shell/tiles.rs` | Pattern A (Storyboard is the model) |
| A panel | One line in `PANELS` in `docks.rs` (the command and the menu item follow) | Log |
| A setting | `shell/settings.rs`, and the saved shape in `persist.rs` | Pattern C |
| A file format | In `app-core`, together with round-trip tests | Pattern D (the board's JSON is the model) |
| A value of the look | In `ui.rs`, as a named constant | [`map/design.md`](map/design.md) |
| A social site | The table in `social.rs` | |
| A start-up argument | `start.rs` | |

## Tests and checking on screen

```powershell
cargo test -p app -p app-core -p web-pane   # pure logic, the disk, the browser part
cargo check -p app                          # add no warnings
```

- Tests use no window, no network and no outside program. Disk tests run in temporary folders. The WinHTTP client's tests talk to a listener on `127.0.0.1` that the test itself starts; the test that touches the real Credential Manager is ignored unless asked for (`cargo test -p app -- --ignored credential_manager`).
- The screen is checked with [`tools/ui-check/post.ps1`](../tools/ui-check/post.ps1). It sends clicks and keys only to the app's own window, so the mouse and keyboard of whoever is using the machine do not move. Always pass `--fresh` and `--folder`, with a folder made for the test.
- The website is checked with [`tools/ui-check/site-shot.mjs`](../tools/ui-check/site-shot.mjs) (a headless Edge that takes pictures).

The steps are in [CONTRIBUTING](../CONTRIBUTING.md); the finer rules are in section 4 of [`map/build.md`](map/build.md).
