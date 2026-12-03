# Lane `clips`: clipping from everywhere, safely, and a view of what was clipped

Read `.lane/rules.md` first. This lane may change `crates/app`, `crates/app-core` and, for part 2 only, `crates/web-pane/src/clip.rs`.

The product's wedge is "look something up, clip it, turn it into a script or a board". Today a page can only be clipped from the Browser pane's toolbar; the SNS columns, where the owner spends the day, have no way to clip; and saved clips can only be found through the file tree. Read first: `crates/app/src/shell/browser.rs` (`on_clipped`, `clip_saved`, `clip_markdown`, `render_column_header`, `overlay_showing`), `crates/app/src/clip_io.rs`, `crates/app-core/src/clips.rs` with its tests, `crates/web-pane/src/clip.rs`, and sections B5, B6, B7, B17, F1, F2, F7 of `docs/research/2026-12-02_code_review.md`.

Do the parts in order; each ends with the tests green.

## Part 1. Clip from anywhere

- A **Clip** button in each SNS column's header, doing what the Browser toolbar's Clip does for that column's page.
- A command `Clip Page` in the registry (`crates/app/src/commands.rs`), in the Browser menu and the palette, with a key that is free everywhere (check the registry, the note editor and the board; `ctrl-d` is the suggestion). It clips the page showing in the focused pane: the showing tab of a Browser pane, or the selected column of an SNS Columns pane. Elsewhere it says that there is no page to clip. Because the registry's keys are reserved in web pages, it works while a page has the keyboard.
- Saving a clip no longer freezes every page: today the "Saved the clip" notification makes the overlay guard swap all pages for pictures until it goes away. Say it in the status bar for a few seconds and in the Log panel instead of a notification (errors stay notifications).
- A selection cut at the 10,000 character limit says so in that message, and the note ends its quote with a line saying it was cut.

## Part 2. Clips that are safe to keep in Git

- Before a clip is saved, its URL is cleaned (pure function in app-core, tested): the user name and password part is removed; the fragment is removed unless it is a plain anchor or a media time (`#t=`), never a token (`#access_token=...`); query parameters that carry credentials are removed by name (`token`, `access_token`, `id_token`, `code`, `auth`, `key`, `apikey`, `api_key`, `sig`, `signature`, `session`, `sessionid`, `password`, `pwd`, and every `X-Amz-*` and `X-Goog-*`), case-insensitively. Tracking parameters (`utm_*`, `fbclid`, `gclid`, `igshid`) go too. When something was removed, the saved message says the link was cleaned.
- The quoted selection is data, not Markdown: each line is written so that it cannot start an image, a link, raw HTML, a wikilink, a tag or a table in the note (escape the characters that would, or the simplest thing that is safe and still reads well in Obsidian). The page title is already escaped; keep that.
- The clipboard version (`clip_markdown`) builds its link with the same function as the note does, so a `)` in a URL cannot break out of the link.
- `crates/web-pane/src/clip.rs`: the JSON that comes back from the page is refused when it is longer than a sane cap (about 200 KB) before it is parsed.
- Tests for each rule, in the style of `crates/app-core/src/clips/tests.rs`.

## Part 3. The Clips view

A new view kind `Clips` (`PaneKind::Clips`, id `clips`, title `Clips`, a fitting Lucide icon, summary such as `Everything you clipped, newest first`). Adding a kind touches `panes.rs` (lists, id, title, icon, summary, `is_built`, tests), `nav.rs` and the tests that count kinds; it gets no `Ctrl+number` key (the nine are taken) and must not change the keys of the others. It is built, so it is a tile in the new-tab chooser.

- It lists the clips in the open folder's `clips/` (parse them with `Clip::from_markdown`; read off the UI thread), newest first: title, the site's host, the day it was clipped, and the first lines of the quote.
- A search field filters by title, host and quote as the user types.
- A click opens the clip's note in a Notes pane (`Shell::open_file`). A small button on the row opens the source page in a Browser pane (`Shell::browse` or what links in notes use), another copies the link as Markdown.
- It follows the disk: a clip saved while it shows appears at once; renamed or trashed clips go.
- Empty states that say what to do: no folder open; no clips yet (`Clip a page from the Browser or an SNS column with the Clip button.`).
- Long lists stay fast: draw only the rows in view.

## Part 4. If there is budget left

A link in an SNS column that asks for a new window opens as a new tab in a Browser pane of the same section instead of replacing the column (B7 in the review).

## Checking on screen (at most eight screenshots)

The Clips view with a few clip files you wrote into your scratch folder (`.lane/scratch/<name>/clips/*.md`), filtered by a search, the empty states, the light theme. Part 1 needs a real page: one launch that shows the SNS columns is allowed for the Clip button in a column header and the status-bar message (use a scratch folder so the clip lands there, and show the saved file in the report). Clipping needs no login.
