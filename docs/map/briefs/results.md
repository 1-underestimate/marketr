# Lane `results`: write down how a post did, and read it back in Analytics

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`. No network, no new crate.

**Start only after the lanes `post-flow` and `publish` are merged** (`docs/map/lanes.md`): this lane edits the same post model and the same view.

## Why

The loop of this app is see → take → build → put out → measure → bring back (`docs/map/README.md`, section 3). The last two stations do not exist: once a post is out, the app forgets it. The owner will not use metered platform APIs and the app does not scrape, so the numbers come from the user: they look at each platform's own screen and copy a few numbers. That must cost seconds, the numbers must live in the post's own file where Obsidian can read and fix them, and one screen must answer "what worked?".

Read first: `docs/map/features.md` ("結果を書く、Analytics" and "自分の数字を読み込む、書き出す"), `docs/map/design.md` (all of it: this lane draws a new screen), "型 D" in `docs/map/build.md` (file formats), `crates/app-core/src/posts.rs` with its tests and everything under `crates/app-core/src/posts/`, `crates/app/src/shell/post_doc.rs` and `post_doc/flow.rs`, `crates/app/src/shell/calendar.rs` (a view that lists posts and filters them by campaign), `crates/app/src/shell/asset_library.rs` (a long list that renders only what is visible).

Do the parts in order; each ends with the tests green. If you run out of budget, stop at the end of a part and say so.

## Part A. Results as data (app-core, pure, tested)

A post file may end with this section:

```markdown
## Results
| date | platform | views | likes | comments | shares |
|---|---|---|---|---|---|
| 2026-12-06 | x | 1200 | 34 | 3 | 5 |
```

- New file `crates/app-core/src/posts/results.rs`. Reading is tolerant and never panics: header names in any case and with spaces around them; the columns `date` and `platform` are required, every other column is a number column whatever its name (`views`, `likes`, `comments`, `shares`, `saves`, `clicks` are the ones the app knows by name; any other is kept and shown under its own name). A cell may be empty, or a number with `,` or spaces as thousands separators, or end in `k` or `m` (`1.2k`). A row the reader cannot understand (bad date, wrong number of cells) is kept in the file untouched and counted as unreadable; it is never dropped and never rewritten.
- A `## Results` heading ends whatever came before it (the base text, a platform's text, a `### Reply`, the `## Review` notes). The text that is counted and posted never includes it. Test this with a file that has all of those at once, in both orders of `## Review` and `## Results`.
- The value "now" for a platform is the row with the newest date for that platform; for equal dates, the later row in the file.
- Adding a row appends one line to the table and changes nothing else in the file, byte for byte (test: every other line identical, the file's line ending kept, a missing final newline handled). If the file has no `## Results` section, it is added at the very end with the header above. If the table has extra columns, the new row has an empty cell for each. If the section exists but its table is unreadable, the app does not write: it says the table needs fixing by hand. Writes go through `Workspace::write_text` with the file's stamp, like every other change to a post.
- A summary for lists: per post, the newest values per platform and their sum over platforms; "no results" is a state, not zeros.

## Part B. In the post (Post Draft)

- A post whose status is `posted` shows one row `Results` under the posting rows: the newest numbers per platform as quiet text, and `Add results`. `Add results` opens the row in place (no dialog): date (today), platform (the post's platforms; the current tab's platform first), and one small number field for each known column the table has (a new table has views, likes, comments, shares). Enter saves, Esc closes. Only digits, `,`, `.`, `k`, `m` can be typed. After saving, the status bar says `Results saved for X` and the row shows the new numbers.
- A post that is not `posted` does not show the row. A post with unreadable rows shows `2 rows could not be read` beside the numbers, and `Add results` still works.
- The three ways in (`docs/map/README.md`, section 4, question 2): the button, a command `post.add_results` in the registry (so it is in the palette), and a key only if one is free (check the registry; do not take a key a view already uses).

## Part C. Analytics (the view)

`PaneKind::Analytics` becomes a built view (`is_built`), drawn by the shell like Calendar. It reads the folder's posts; it writes nothing.

- **The list**: one row per post that is `posted` or has results: the date it went out, its first line, its platforms, then the newest views, likes, comments, shares (summed over the platforms shown). A post without numbers shows `No results yet` in the quiet colour and sorts last when sorting by a number. Click a row to open the post (the same way Calendar does). Renders only the rows in view.
- **Above it**: a filter row (platform: all or one; period: 7, 30, 90 days, all; campaign, when any post has one) and the totals for what is shown. Then one small chart: the chosen number (views by default; a click on a column header chooses and sorts) summed per week of the posting date, as bars drawn with the app's own canvas. Colours come from the roles in `design.md` (bars in the quiet text colour; orange is not used here: it means "here now"). The chart is a help, not the point: at most 120 px high, hidden when the pane is shorter than 320 px.
- **Empty**: follows the empty-screen pattern in `design.md`. With no posted posts: one line saying that posted posts show up here with the numbers you write down, and a button that opens the Calendar. With posted posts but no numbers: the list is shown and each row says `No results yet`.
- **Export**: `Export CSV...` writes what the list shows to `exports/analytics-YYYY-MM-DD.csv` in the folder, never over an existing file (`-2`, `-3`). UTF-8 with a byte-order mark (Excel on a Japanese system reads it right), CRLF, quoting by the usual CSV rules, and a cell that starts with `=`, `+`, `-` or `@` gets a leading `'` so a spreadsheet does not run it as a formula. The status bar names the file; a click on it shows the file in the tree.
- Importing a platform's own CSV is **not** in this lane (it needs a table of each platform's column names and a preview step: a brief of its own).

## Checking

- Tests: everything in Part A; the summary and the sorting and filtering of Part C as pure functions in `crates/app/src/` (not in the view); the CSV writer (quoting, the formula guard, the byte-order mark, no overwrite); the colours of the chart readable in both themes, as the post statuses are tested.
- On screen, at most eight screenshots, in a scratch folder with six or more posts you write for it (several platforms, two campaigns, one with unreadable rows, one without results): the row in a posted post and adding results; the file after (show its last lines in the report); Analytics with the list, the filter and the chart; sorted by likes; the empty state in an empty folder; a pane 320×220; the light theme; the exported file's first lines.
- Say in the report what you decided where this brief did not, and anything about the file format you would change before it is used for real: after this lane ships, the format is a promise to the user's files.
