# Lane `posts`: Post Draft and Content Calendar become real

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`.

Post Draft and Content Calendar are sketches today (`post_editor` and `calendar` in `crates/app/src/views.rs`). Make them the place where the user writes a post once, fits it to each platform, plans the day it goes out, and **posts it by hand**: the app never posts, schedules or reminds through any service. Read first: `crates/app-core/src/clips.rs` and `clips/tests.rs` (a kind of Markdown file with frontmatter, read and written safely), `crates/app-core/src/notes/frontmatter.rs`, `crates/app-core/src/text_file.rs` (`read_text`, `write_text`, `FileStamp`), `crates/app/src/note_io.rs` and `shell/notes.rs` (how a file is edited, saved by itself, flushed at quit, and what happens when it changed on disk), `crates/app/src/social.rs` (`SITES`: the platforms the app knows), and `crates/app/src/shell/storyboard.rs` (a recent pane that edits files of its own).

Do the parts in order; each ends with the tests green. If you run out of budget, stop at the end of a part.

## Part A. A post as a file (`crates/app-core`, pure, tested)

A post is a Markdown file in `posts/` of the open folder, readable and editable in Obsidian:

```markdown
---
type: post
title: Launch teaser
status: draft
date: 2026-12-05
platforms: [x, instagram]
---
The text every platform starts from.

## X
A shorter version for X. #launch

## Instagram
A longer caption for Instagram.
```

- `status` is one of `idea`, `draft`, `ready`, `posted`. `date` (optional) is the day it is planned for or went out, `YYYY-MM-DD`. `platforms` are ids from `social::SITES` (pass the known ids in; app-core does not depend on the app).
- The body before the first platform heading is the base text. A `## <Platform name>` section is that platform's own version; a platform without one uses the base text.
- Reading and writing round-trip: frontmatter keys this version does not know stay, in place; other headings and text the user added stay; a file that is not a post (`type` is something else or missing) is not touched. Never panic on any input.
- The file name comes from the title, made safe the way clips do it; renaming the title does not rename the file (say so in a comment; version one).
- Counting, per platform, in one table with a comment that these limits change and where the number came from: X 280 with its weighting (most CJK characters count 2, a URL counts 23), Instagram caption 2,200 characters and 30 hashtags, TikTok caption 2,200, Threads 500, YouTube title 100 and description 5,000. Count what the platform counts (user-perceived characters, not bytes). A function gives the count, the limit and how many hashtags a text has.
- Listing the posts of a folder (off the UI thread, by the caller), and the posts of a month by day.
- Tests in the style of `clips/tests.rs`: round trip, unknown keys kept, not-a-post untouched, each counting rule (Japanese text, emoji, URLs), dates that are not dates, the month listing.

## Part B. Post Draft

- Left, a list of the folder's posts: title, a status dot, the date; a search field; a `New draft` button. Newest change first.
- Right, the selected post: title; status (four choices); date (the library's date picker if it is simple, `gpui_kit::component::time`, else a text field that says when it is not a date); a toggle per platform; the base text; and a tab per chosen platform with that platform's text. A platform that has no version of its own shows the base text greyed with a button `Write a version for X`; with one, a button to go back to the base text.
- Under each text: `123 / 280` and the hashtag count, turning to the warning colour over the limit. Nothing is cut or blocked: the user decides.
- `Copy` puts that platform's final text on the clipboard (to paste into the platform by hand) and says so in the status bar. `Mark as posted` sets the status to posted and the date to today if it had none.
- Saves by itself like a note (about half a second after a change, and at quit). The file changed on disk while there are no unsaved changes: it is reloaded. With unsaved changes: the user is asked (keep mine or load the file), as notes do. Never overwrite silently.
- Nothing is created until the user types a title or text in a new draft.
- Empty states: no folder open (with an Open Folder button); no posts yet.
- A narrow pane shows the list or the editor, with a way back.

## Part C. Content Calendar

- A month grid, Monday first, today marked, with `Previous`, `Next` and `Today`. Each day lists its posts as small chips: the title, the status colour, the marks of its platforms (`social::SITES` has the marks; see how SNS tabs draw them in `shell/tiles.rs`).
- A click on a chip opens that post in a Post Draft pane of the section (one that is there, else a new one). A click on an empty day starts a new draft dated that day.
- A chip dragged to another day changes the post's date (and saves). If dragging between days cannot be made solid, give the chip a small menu `Move to...` with a date picker instead, and say which you built.
- Posts without a date are listed beside the grid under `No date`, and can be dragged onto a day.
- It follows the disk and the Post Draft pane: an edit there shows here at once.
- Small panes: the grid keeps seven columns and shrinks the chips to dots with a count before it clips.

`PaneKind::PostEditor` and `PaneKind::Calendar` become built (`is_built`, the test with both lists, new summaries), and the two sketches leave `views.rs`.

## Checking on screen (at most ten screenshots)

In a scratch folder with a handful of posts you wrote (different statuses, dates in this month, Japanese text, one over the X limit): the list and the editor, a platform tab over its limit, a new draft being typed and the file it made (show it in the report), the calendar with chips, a post moved to another day and its file after, the light theme, a narrow pane, the empty states.
