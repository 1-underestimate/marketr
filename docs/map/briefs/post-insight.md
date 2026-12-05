# Lane `post-insight`: hide ads on X, show each post's engagement score, and a right-click menu in Clips

Read `.lane/rules.md` first. This lane may change `crates/web-pane`, `crates/app` and `crates/app-core`. No new crate, no network request from new code.

## Why

The owner, on 2026-12-04, using the per-post Clip button: "Clip の機能いいね。もっと広告を無しにしたり、拡張機能にあったエンゲージメントの値を見れるようにできる？"

Two things: promoted posts get in the way of reading a timeline, and the owner's own extension (X Score) shows a score on every post that they want to see in the app's own work too: on the post, and kept with what they clip.

Read first: the lane `post-clip` as merged (`crates/web-pane/src/post_clip.rs`, the page script under `crates/web-pane/src/post_clip/`, its fixtures and `crates/web-pane/tests/post_clip/check.ps1`, `crates/app-core/src/clips/post.rs`), `docs/map/reports/post-clip.md`, the decision entries about it in `memory/decisions.md` (the decoy limit, the DevTools choice), and the owner's extension, read only: `C:\Users\Spla2\OneDrive\BACKUP\Downloads\x-score-extension-master\x-score-extension-master` (`score.js` holds the score; `content.js` how it reads a post and the class of its badge). It is the owner's own work under the MIT licence: porting its formula is allowed, with its notice in `THIRD_PARTY_NOTICES.md`. Never change or copy its files.

## What to build

### 1. Hide promoted posts on X

- In the X adapter of the page script: a post marked as an ad (find how both of X's web clients mark one; the label reads "Ad" or "プロモーション" in the post's corner on today's client; look for a stable attribute before relying on text, and accept the label in English and Japanese) is hidden: its timeline cell is collapsed by style, nothing else. The script never clicks "Not interested", never reports, never blocks a request, never touches the page's own data.
- A setting, `Hide ads on X`, on by default, next to `Clip button on posts` ("型 C"). Off means the script does not hide (a reload shows them again).
- The Log panel gets one line per page with how many were hidden (no addresses beyond the site). Nothing in the status bar: it is not news.
- Ads on other sites are not this lane's job. The documents say that a general ad blocker the user trusts (for example uBlock Origin Lite) can be added under Settings > Extensions.

### 2. The score

- Port `calculateScore` from the owner's `score.js` to Rust in `crates/app-core` as a pure function, with the weights and steps written as they are there and a comment that names the source. Its inputs are what the page shows of a post (text, replies, reposts, likes, views, bookmarks, media, video, verified mark, and whatever else the formula reads): extend what the post script already reads so that it has all of them.
- Parity is the test: run the original `score.js` with node on a table of at least thirty inputs (short and long text, Japanese, numbers with k and M, no views, verified and not, media, video) and check that the Rust function gives the same result to two decimals. Keep the table and the node script with the tests.
- On the post: a small quiet score beside the Clip button (the number only, the format X Score uses), the same fixed size whatever its value, and a tooltip that says what it is ("Engagement score, from the counts shown on this post (X Score formula)"). If the post already carries the X Score extension's badge, the app's score is not added (the owner sees one number, not two).
- A setting `Engagement score on posts`, on by default.
- In the clip: the note of a clipped post gets `score: <number>` in its front matter beside `author` and `posted`, and the counts line says the score next to the counts. Older clips read as before.
- In the Clips view: the score shows on a post's row, and the list can be sorted by it.

### 3. What stays out

Scores for other platforms, a score history over time, sending the score anywhere, filtering posts by score (the extension does that for those who want it).

## Checking

- Tests: the parity table; the ad detection on fixtures for both clients (an ad, a normal post, a post that merely contains the word "Ad"); the clip note with `score`; an older clip unchanged; sorting by score.
- Extend `check.ps1` (it drives a headless Edge through `tools/ui-check/site-shot.mjs` on local fixtures, with no network): ads hidden and normal posts left; a score beside each button; no score where the extension's badge is present; the settings off.
- On screen, at most six screenshots, `--fresh`, a scratch `--folder`, a `-Temp` of your own, one app copy at a time, no login: a public post's page on x.com with the score and the button; the same with `--extension <the owner's folder>` (one number, not two); the Clips view sorted by score; the settings. Ads only appear on a logged-in timeline: say plainly that nobody but the owner can see the hiding on the real site.
- Before you finish: no app copy of yours running, `pwsh tools/dev/stop-test-browsers.ps1` prints `No leftover test browsers.`
- Report (Japanese): what the owner should check first on their own timeline, the parity result, how ads are recognised and how that could break when X changes its pages.

### 4. A right-click menu in the Clips view (the owner asked for it the same day)

Today a row in Clips can only be clicked (opens the note) or use its two small buttons (open the page, copy the link as Markdown). Add a context menu on right-click (and on the `Menu` key / `Shift+F10` for the selected row), built the way the file tree's context menu is (`crates/app/src/shell/file_tree/`), acting on the row that was clicked:

- `Open Note`, `Open Page in Browser`, `Open Beside` only if the app has a way to open beside today (otherwise leave it out);
- `Copy Link as Markdown`, `Copy Address`, `Copy Text` (the quoted text of a post clip, or the selection of a page clip);
- `Put on Board` (what dragging a clip onto a board does, onto the board open in this section; disabled with a reason when none is open), `New Post Draft from Clip` if the app has a way to start a draft from text today (otherwise leave it out and say so in the report);
- `Show in File Tree`, `Rename...` (the same inline rename the tree uses), `Move to Recycle Bin` (asks first, as the tree does).

Every entry is also a command in the registry acting on the selected clip, so it is in the palette. Write a short "Clips" section in `docs/guide/usage.md` and `usage.ja.md` that lists what can be done in Clips: click, the two buttons, right-click, drag to a board, and the sort.

The owner added, the same day: "消すとか編集、ラベル付けなど" (delete, edit, labels). So the menu and the view also get:

- `Edit` (opens the clip's note in Notes, in edit mode, at the end of the front matter) and `Delete` (the Recycle Bin, asking first; several selected clips at once, with the count in the question). `Ctrl+Click` and `Shift+Click` select several rows; the menu then acts on all that it can (Open and Rename only on one).
- **Labels.** `Labels...` on one or several clips opens a small list of the labels used in the folder's clips, with checkboxes, and a field to type a new one; `Enter` applies. A label is written to the clip note's front matter as `tags:` in the form Obsidian reads (`tags: [idea, competitor]`), keeping every other key and line of the file as it was ("型 D"); if a note already has `tags` in another valid form (a list on several lines, a single string), read it and keep that form when writing. Labels show on the row as small quiet chips; above the list a row of the labels in use filters the view (click one, click again to clear; several mean all of them). Search Everything (`Ctrl+K`) finds clips by label too, if that is a small addition to its clip matching.
- Tests for `tags` in every form Obsidian accepts, written and read back with nothing else in the file changed, and for an unreadable front matter (never written).
