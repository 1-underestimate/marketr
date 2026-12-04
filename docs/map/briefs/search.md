# Lane `search`: one box that finds anything in the folder and the app

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`. No new crate, no network.

## Why

The owner, on 2026-12-04: "ALT + space で全体検索もできるようになってる？" It is not. The app has three separate boxes, each for one thing: go to a note by name (`Ctrl+P`), search inside notes (`Ctrl+Shift+F`), run a command (`Ctrl+Shift+P`). But the folder now holds notes, clips, posts, boards, pictures and videos, and the app holds views, open pages, settings and guide pages. Someone who remembers a phrase does not remember which of those it was in. One box, opened by one key from anywhere, that searches all of it and goes there: that is the shortest bridge between every station of the loop (`docs/map/README.md` section 3).

Read first: `docs/map/README.md` sections 2 to 5, `docs/map/design.md` (all of it: lists, rows, the empty state, the checklist in section 11), "型 B" and "型 F" in `docs/map/build.md`, `crates/app/src/shell/overlays.rs` (the command palette: how an overlay with a query and a list is built, its keys, how it opens over pages), `crates/app/src/commands.rs`, how `Go to Note` and `Search in Notes` find things today (`crates/app/src/shell/notes.rs`, `shell/index.rs`, `crates/app-core/src/notes/`), `crates/app/src/clip_list.rs` (`search_words`), `crates/app/src/post_plan.rs` (`search`), `crates/app/src/assets.rs`, `crates/app-core/src/walk.rs`, `crates/app/src/guide.rs`, and how each view opens a file it is given (a note, a clip, a post, a board, an asset).

## What to build

### 1. What it finds

Typing searches all of these at once; each result says what kind it is:

- **Notes**: by name and by text (the line that matched is shown).
- **Clips**: by title, address and text. **Posts**: by text, campaign and status. (Both are Markdown files in the folder; use what the notes' search already knows about them rather than reading files a second time, and show them as what they are, not as plain notes.)
- **Boards**: by name, and by the text written on them if that is cheap with how boards are stored; say which you did.
- **Files**: any other file in the folder by its name (pictures, videos, PDFs).
- **Commands**: every command of the registry, as the palette lists them, with their keys.
- **Guide pages**: by title and heading.
- **What is open**: the sections by name, and the pages open in Browser tabs by title and address.

Japanese must work as well as English: match by substring, case-folded, with no assumption that words are separated by spaces. Several words mean all of them, in any order. Folders the app already skips (`.git`, `.obsidian`, and what `walk.rs` skips) stay skipped.

### 2. How it behaves

- One overlay in the middle of the window, built like the palette and wider (about 680). A field on top; under it the results, grouped by kind in a fixed order, best first inside a group; the first result is chosen. With nothing typed: what was opened most recently (a handful), then nothing else. With no match: one quiet line that says so and offers `Search in Notes...` with the same words.
- Up and Down move, `Enter` goes there, `Esc` closes at once. `Tab` and `Shift+Tab` step a filter: All, Notes, Clips, Posts, Files, Commands, Guide; the filter is shown as chips under the field and can be clicked. A leading `>` means Commands, as people expect from other editors.
- Going there: a note opens in Notes at the line that matched; a clip and a post open in their own views; a board opens in Storyboard; a file opens the way the file tree opens it; a command runs; a guide page opens in the Guide; a section or an open page comes to the front. It opens where a view would open today (the focused pane's tab, or beside when held with `Ctrl+Enter`, if "beside" exists for that kind today; do not invent placement).
- Results appear as the user types and the typing never waits for them: the search runs off the UI thread, an older search is dropped when a newer key arrives, and a folder with thousands of files still shows the first results within a blink. The list renders only what is in view.
- It reads only. Nothing is created, changed or indexed to disk beyond what the app already keeps.

### 3. The key

- A command `Search Everything` (`search.everything`), in the palette, in the menu bar where `Go to Note` is, and with the key `Ctrl+K`.
- The owner asked for `Alt+Space`. Two facts: on Windows that key opens the window's own system menu, and on the owner's machine a launcher (Flow Launcher) holds it system-wide, so the app never sees it while the launcher runs. Find out whether this app can receive `Alt+Space` at all when nothing else holds it (try it in your copy; you cannot stop the owner's launcher, so if it swallows the key, say that you could not test it and how you reasoned). If the app can receive it, bind it as a second key for the same command; if it cannot, do not, and say why in the report. Do not register a system-wide hot key: this lane's box belongs to the app's own window.
- `Go to Note`, `Search in Notes` and the palette keep working as they are.

## Checking

- Tests, pure: matching (Japanese, mixed case, several words, no spaces), ranking (a name match before a text match, a recent thing before an old one, stable order), the filters and the `>` prefix, each kind's "go there" target, dropping a stale search, the skip list.
- A scratch folder with a few hundred files of every kind that you generate (Japanese and English text, a clip, posts with campaigns, a board, pictures by name): time a search in a test and give the numbers.
- On screen, at most eight screenshots, `--fresh`, the scratch `--folder`, one app copy at a time, never the social section: the box empty (recent things); a query with results in several groups; a Japanese query; the filter chips; no match; going to a note at its line; going to a post; the light theme and a small window.
- In the report: what `Alt+Space` turned out to be; what "boards by text" turned out to cost; what is not searched yet and why.
