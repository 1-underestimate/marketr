# Lane `extract`: turn the page you are reading into a note

Read `.lane/rules.md` first. This lane may change `crates/app`, `crates/app-core` and `crates/web-pane` (the clip script and how its result comes back; nothing in `policy.rs`, `local.rs` or the navigation rules).

## Why

Research is: open a page, read it, keep what matters. Today the only way to keep something is Clip, which saves the address and the selected text. The user still copies article text, link lists and tables by hand. The design is in `docs/map/features.md`, "抜き出す". Read it, then `crates/web-pane/src/clip.rs` and how `view.rs` / `native.rs` run the selection script and return its result, `crates/app/src/shell/browser.rs` (`on_clipped`, the toolbar), `crates/app-core/src/clips.rs` with its tests, and section F of `docs/research/2026-12-02_code_review.md`.

## The line this lane must not cross

It works on **the page the user opened and is looking at**, and nothing else. No request is made for any other page, no page is loaded in the background, nothing is retried, crawled or queued, and nothing is done to look like another browser or to get past a site's checks. A page that did not load cannot be extracted. The script only reads the page: it changes nothing in it, clicks nothing, and takes no cookies, storage or tokens.

## What to build

Do the parts in order; each ends with the tests green.

### Part A. The extractors (JavaScript run in the page, results checked in Rust)

One read-only script per kind, each returning JSON with a size cap applied in the page and again in Rust before parsing:

- **text**: the main article as blocks (headings with their level, paragraphs, list items, quotes, code), chosen the way reader modes do (the element with the most text in paragraphs, skipping navigation, footers, asides and hidden elements). Links inside the text keep their address.
- **links**: every visible link's text and absolute address, duplicates merged, in page order.
- **table**: the tables of the page (or the one nearest the selection) as rows of cell text, with the header row marked.
- **list**: the user points at one item (click, with the item under the pointer outlined while choosing; Escape cancels), the script finds the repeating container that item belongs to (siblings with the same tag and class shape), and returns each item's text lines and first link.

Rust turns each result into Markdown (pure, in `crates/app-core`, tested): blocks to Markdown, links to a list, tables to Markdown tables (cells with `|` and line breaks escaped), list items to a list. Everything that comes from the page is data: escaped so it cannot start an image, raw HTML, a wikilink or a table of its own, with the same functions clips use (if the `clips` lane has landed, reuse its escaping and its address cleaning; if not, add them here in the same place, `crates/app-core/src/clips.rs`). Addresses are cleaned of credentials and tokens the same way.

### Part B. Saving

The result is saved as a clip (`clips/`, `type: clip`, the same file naming) with one more frontmatter key, `extract: text | links | table | list`, and the Markdown as its body. A result over 1 MB of Markdown is cut at a block boundary and ends with a line that says it was cut.

### Part C. The button

- An `Extract` button beside Clip in the Browser toolbar, opening a small menu: Text, Links, Table, Pick similar items. Commands for each in the registry (palette and the Browser menu; no keys).
- After saving: a line in the status bar and the Log (not a notification), and the note opens in a Notes pane beside the page.
- Nothing to extract (no article found, no table): it says so and saves nothing.

## Checking

- Tests for the Markdown builders with canned extractor output, including hostile input: text that looks like Markdown or HTML, `|` in cells, huge input, addresses with tokens.
- On screen (at most eight screenshots), on pages that need no login and allow reading: an article page extracted as text and the note it made, a page with a table, the link list, and Pick similar on a list page with the outline showing. Use a scratch folder so the clips land there, and show two of the saved files in the report. If a page refuses to load in the embedded browser, pick another page; do nothing to get around it.
