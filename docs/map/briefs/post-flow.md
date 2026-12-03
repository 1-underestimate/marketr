# Lane `post-flow`: from a finished draft to a post, without leaving the app

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`. It builds on the Post Draft and Content Calendar views (lane `posts`, merged): read `crates/app-core/src/posts.rs` with its tests, `crates/app/src/shell/post_draft.rs`, `post_doc.rs`, `posts.rs`, `calendar.rs`, and `crates/app/src/social.rs` before you start. Another lane, `publish`, is adding real posting through a service at the same time; it owns that part and will add one row of its own to the Post Draft view. Do not build sending.

The owner's rule for everything here: **the app prepares everything; nothing goes out unless the user presses.** This lane never sends anything anywhere: it opens pages, copies text, and edits the user's own post files.

Do the parts in order; each ends with the tests green. If you run out of budget, stop at the end of a part.

## Part A. More in a post file (`crates/app-core/src/posts.rs`, pure, tested)

All optional, all kept when unknown to an older build, all readable in Obsidian:

- `status` gains two values: `review` (waiting for someone's yes) and `scheduled` (handed to a service to go out later; the `publish` lane sets it). Order for display: idea, draft, review, ready, scheduled, posted.
- `campaign: <name>`: free text; posts with the same name belong together.
- `assets: [path, ...]`: files of the open folder that go with the post (paths inside the folder).
- `from: <path>`: the note or clip the post was made from.
- Under a platform's heading, a sub-heading `### Reply` holds the text of the first reply (for a link the user does not want in the post itself).
- A heading `## Review` holds notes from whoever reviewed it; the app shows it and never rewrites it.
- **Links**: a function that finds the links in a text and says, for each, which of its query parameters are tracking marks a share button adds (they tell the service who shared the link), by name, case-insensitively: `igshid`, `igsh`, `si`, `fbclid`, `gclid`, `gbraid`, `wbraid`, `dclid`, `msclkid`, `twclid`, `ttclid`, `mc_eid`, `mc_cid`, `_hsenc`, `_hsmi`, `ref_src`, `ref_url`, and on `x.com` / `twitter.com` links the pair `s` and `t`. It returns the cleaned link too. `utm_*` parameters are not on that list: the user adds those on purpose; report them separately. Reuse the URL handling the clips module has (`crates/app-core/src/clips.rs`) rather than a second parser.
- **UTM**: a function that adds `utm_source=<platform id>&utm_medium=social&utm_campaign=<campaign>` to the links of a text, leaving a link that already has any `utm_` parameter alone, keeping fragments in place, and encoding the campaign name.
- **Compose links**: for each platform id, the official page that opens that platform's composer, and whether it accepts prefilled text: X `https://x.com/intent/post?text=`, Threads `https://www.threads.net/intent/post?text=`, Bluesky `https://bsky.app/intent/compose?text=`; Instagram, TikTok and YouTube have no such link, so they get their upload page and no text. Put the table in one place with a comment that these addresses change. Text is percent-encoded; a text too long for a URL (keep it under 2,000 characters of URL) falls back to "page only, text on the clipboard".
- **Checks before going out**: a pure function from a post to a list of findings, each with the platform it is about: over the limit; no date; an asset that is not in the folder (the caller says which paths exist); a link with tracking marks; a link that carries credentials or a token (reuse the clips module's rule); the same text already posted to the same platform in the last 30 days (the caller passes the other posts).
- Tests for each, in the style of `posts/tests.rs`, including Japanese text and odd URLs.

## Part B. The Post Draft view

- **Campaign**: a field that offers the names already used in the folder and takes a new one. The post list and the Calendar can be filtered by campaign.
- **Assets**: the post's files as small tiles (image thumbnails as the Asset Library draws them, if that view is in the code; else names with icons), an `Add...` picker over the folder's media, remove with a click. Files are referred to, never copied.
- **First reply**: under each platform's text, a collapsed `Reply` field with its own count.
- **Links**: when a platform's text holds a link with tracking marks, a quiet line under it says so (`This link carries a mark that tells Instagram who shared it.`) with `Clean` (rewrites the link in the text; one undo step). `Add UTM` shows before and after for each link and applies on confirm; it is offered only when the post has a campaign.
- **Before going out**: when the status is set to `ready`, and above the row below, the findings of Part A's check as a short list. They inform; they never block.
- **Going out by hand**, one row per platform tab: `Copy text` -> `Open <platform>` -> `Copy reply` (if there is one) -> `Show files` (if there are assets: opens the folder in Explorer with the first selected) -> `Mark as posted`. `Open <platform>` brings that platform's SNS column to the front when the section has one, else opens a Browser tab, at the compose link from Part A (prefilled where the platform allows).
- **`Open all`**, once for the whole post: opens every chosen platform's composer as above, each in its own Browser tab, and puts the first platform's text on the clipboard; the status bar says what was opened and that pressing Post is the user's step. Nothing is typed into or clicked on a page by the app, ever.
- **Review**: `Ask for review` sets the status to `review` and writes `exports/review/<post name>.md` (never overwriting: a number is added): the title, the date, each platform's final text with its count, the reply texts, the asset names, and an empty `## Review` section for the reviewer. The view shows the post's `## Review` notes read-only when it has any. `Approve` sets `ready`. A setting `Posts need approval before they go out` (off by default; follow "型 C" in `docs/map/build.md`) makes `Mark as posted` and `Open all` ask first when the status is not `ready`.
- **Plan again**: on a posted post, `Plan again...` asks for a day and makes a new draft with the same texts, `from:` pointing at the old post, status `draft`.
- Everything saves by itself as the view already does; a file changed on disk is still never overwritten without asking.

## Part C. The Calendar

- Status colours for the two new statuses from the theme's roles (see `docs/map/design.md`, section 2), told apart from the others in both themes.
- A campaign filter beside the month controls.

## Checking on screen (at most ten screenshots)

In a scratch folder with posts you wrote: a post with a campaign, assets and a first reply; a link with `igshid` flagged and after `Clean`; `Add UTM` before and after; the findings list; the hand row and what `Open X` opened (one launch that shows web pages is allowed: set `TEMP` and `TMP` as the rules say; no login is needed to see that the composer link opened with the text in its address); `Ask for review` and the file it wrote (show it in the report); `Plan again`; the calendar filtered by a campaign; the light theme; a narrow pane. Do not press the Copy buttons (they would overwrite the owner's clipboard): their text is covered by tests.
