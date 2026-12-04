# Lane `post-clip`: a Clip button on every post, inside the page

Read `.lane/rules.md` first. This lane may change `crates/web-pane`, `crates/app` and `crates/app-core`. No new crate. No network request from new code.

## Why

The owner, on 2026-12-04: "clip が雑すぎる。今のところわざわざその post を開いて clip しか選択がない。開かなくても、extension のボタンみたいに post ごとに表示されるように中に埋め込んでくれ。clip を右上じゃなくて post ごとにして。"

Today a column has one `Clip` button for the whole page. To keep one post from a timeline the user has to open that post, press Clip, and go back. The unit people want to keep from a social site is the post. The owner's own browser extension (X Score, below) already shows a badge on every post of X's timeline; a Clip button should sit on each post the same way, so taking a post is one press without leaving the timeline. This is the bridge "see → take" in `docs/map/README.md`, and it is the shortest it can be.

Read first: `docs/map/README.md` sections 2 to 5, "型 D" and "型 E" in `docs/map/build.md`, `crates/app-core/src/clips.rs` with its tests (what a clip is, how it is named and saved, `clean_url`, how secrets in addresses are treated), `crates/web-pane/src/extract.rs` and `crates/web-pane/src/extract/*.js` (the last lane that put a script into a page: how it is injected, how its answer is size-capped and read as data, how Pick adds its one element in a closed shadow root and removes it), `crates/web-pane/src/native.rs` around `CallDevToolsProtocolMethod`, `crates/web-pane/src/policy.rs`, and in `crates/app/src/shell/browser.rs` `clip`, `clip_focused_page` and `clip_saved`.

For how X's pages are built, read the owner's extension (read only; never change it, never copy it into the repository): `C:\Users\Spla2\OneDrive\BACKUP\Downloads\x-score-extension-master\x-score-extension-master\content.js`. It is theirs, MIT, and kept working against the real site: it finds posts in both of X's web clients, the permalink, the text, the counts. Take the selectors from it, and say in a comment where they came from.

Another lane, `social-deck`, is rebuilding the row above the columns at the same time (the column header's `Clip` button moves into a menu there as `Clip page`). Do not touch the header, the strip or `tiles.rs`; your work is inside the page and in what happens when a post is clipped.

## What to build

### 1. The button in the page (X first)

- On x.com and twitter.com, in the Browser and in an SNS column alike, every post gets one small Clip button in its row of actions (reply, repost, like, views, bookmark, share), at the end. It looks like it belongs to the app, quietly: the app's clip icon in the grey of the row's own icons, the app's accent on hover, and after a press a check mark and `Clipped` that stay while the page lives. It lives in a closed shadow root so the site's styles and ours do not touch.
- Posts appear as the user scrolls: the script watches for them the way the owner's extension does and never does work proportional to the whole page on every change. A post that has left the page costs nothing.
- The script only reads and only adds that one element per post. It never clicks, types, scrolls, opens "Show more", follows a link, plays a video, makes a request or touches cookies and storage.
- Build it as one small adapter per site (how to find a post, where the button goes, how to read the post) behind one common script, so that Threads, Instagram, TikTok and YouTube can be added later as adapters. In this lane only X gets one; on other sites nothing changes.

### 2. What a press takes

From the post element only: its permalink; the author's name and handle; the text as shown (line breaks kept, links as their real addresses where the page shows them, not the shortener's); the time (the `datetime` the page carries); the addresses of its pictures; whether it has a video (the video itself is not fetched); a quoted post's permalink, author and text when there is one; who reposted it when the timeline says so; and the counts the page shows (replies, reposts, likes, views, bookmarks), which are numbers as of that moment. If the text is cut with "Show more" on the timeline, take what is shown and mark the clip as cut.

### 3. From the page to the app, safely

The page is not trusted. X's own scripts, or anything else running in the page, must not be able to make the app save a clip, and must not be able to read anything from the app.

- The press reaches the app through a channel the page's own scripts cannot call or imitate. The Chrome DevTools Protocol has what this needs (a script added to every new document in an isolated world of its own, and a binding exposed only to that world, whose calls arrive as events); WebView2 passes both through. Choose the mechanism, and prove the claim: a test page whose own script tries every way you can think of to trigger a clip must fail to.
- Only a real press by the user counts (`isTrusted`), one clip per press.
- In the app, what arrives is data: a size limit on the whole and on each field; the permalink must be an `https` address on x.com or twitter.com of the shape `/<handle>/status/<digits>` or it is refused; every address goes through `clean_url`; the file name goes through the same naming as every clip; nothing from the page is used as a path, a command or markup. A flood is cut off (more than a few clips a second cannot be a person).

### 4. The clip

- A post becomes a clip note through the existing clip code, in the Clips folder, like any other clip: never over an existing file, readable in Obsidian, listed in the Clips view at once. Do not invent a second format. Extend the clip note the smallest way that holds a post: the address is the post's permalink, the title names the author, two new keys in the front matter (`author`, `posted`), the text as a quote, the pictures as a list of links, the quoted post as a nested quote with its link, and one plain line of counts that says they are as of when it was clipped. Older clips read as before; unknown keys are kept as they are today. Describe the shape in `docs/guide/files.md` and `files.ja.md`.
- The same post clipped again does not make a second file: the status bar says it is already in the clips and names the file. (When the page loads, posts already in the clips may show as `Clipped` from the start if that is cheap with what the app already knows; if not, leave it.)
- After a press the status bar says `Clipped @handle's post` ("型 E"); a failure says why in plain words. Nothing is asked: a clip is small and undoable by deleting a file.
- A clipped post can be dragged or placed wherever a clip can go today (the board, a note): nothing new, but check it still works with the new keys.

### 5. Turning it off

One setting, on by default: `Clip button on posts`. Off means the script is not added to new pages at all. ("型 C" for how a setting is added.)

## Checking

- Tests in Rust: the reader of what the page sends (every refusal above), the clip note for a post (text with line breaks, pictures, a quote, a repost, cut text, counts; round trip; an older clip unchanged), no second file for the same post, the flood limit.
- The page script against fixtures: write small local pages that reproduce the post markup of both of X's clients (from the owner's extension's selectors), and drive them in a headless browser with `tools/ui-check/site-shot.mjs` (it closes the browser it starts; do not write a runner of your own). Show: a button on every post, including ones added after load; none added twice; what a press sends; and the hostile page of part 3 failing.
- On screen, at most eight screenshots, `--fresh`, a scratch `--folder`, a `-Temp` of your own, one copy at a time (the owner is using this machine and the social sites are heavy). You have no account and must not log in or make one: use a public post's own page on x.com, which shows that post to a visitor. If one step needs a click inside the page, post the mouse messages to the page's child window of YOUR copy only (found under your copy's main window; never SendInput, SetCursorPos, SendKeys or SetForegroundWindow). Show: the button on the post, after the press, the status bar, the note in the Clips view and its file, a second press on the same post, the setting off, the light theme.
- Say plainly at the top of the report what nobody has seen: a logged-in timeline, a long scroll, X's other web client if you could not reach it. List what the owner should try first on their own timeline.
