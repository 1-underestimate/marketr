# Folders and files

**English** | [日本語](files.ja.md)

What is saved, where, and in what form. In Marktr the files on disk are the truth, and the app is a tool that reads and writes them.

[Documentation home](../README.md) · [Usage](usage.md)

## Two places

| Place | What is in it | Whose it is |
|---|---|---|
| **The folder you open** | Notes, clips, posts, boards. Markdown and JSON | Yours. Put it in Git, open it in Obsidian, edit it with another editor |
| **The app's settings** (outside the folder) | The layout of the screen, the browser's logins | The app's. Kept outside so your folder stays clean |

## Inside the folder you open

The folder can have any shape. The app uses only these names of its own: `clips/`, `boards/`, `posts/` and `exports/` (with `exports/review/`).

```
your folder/
├─ clips/                         one file each time you press Clip or Extract
│   └─ 2026-12-01 A hook is decided in the first 3 seconds.md
├─ boards/
│   ├─ storyboard.json            a board (every boards/*.json is a board)
│   └─ storyboard.md              the text area beside it (same name as the board)
├─ posts/                         drafts of posts, one post per file
│   └─ Launch teaser.md
├─ exports/                       what Convert / Compress made
│   ├─ clip discord.mp4
│   └─ review/                    a post written out for someone to review (Ask for review)
│       └─ Launch teaser.md
├─ notes/                         notes can live in any folder
│   ├─ Hooks.md
│   └─ Formats.md
└─ (images, videos, PDFs and so on, wherever you like)
```

None of these is made until you draw, write or clip something. Opening a folder adds nothing to it.

### Notes

Ordinary Markdown files (`.md`).

```markdown
---
title: Hooks
tags: [script, hook]
aliases: [the hook]
---

# Hooks

What the first sentence promises. The forms are in [[Formats]], the timing in [[Timing|when to post]].
```

- The part between `---` lines at the top (the frontmatter) is optional. `title`, `tags` and `aliases` are read. It is not shown in the preview.
- `[[Note name]]`, `[[Note name|shown text]]` and `[[Note name#Heading]]` are links, written the way Obsidian writes them.
- The index behind links, backlinks and search is built from the files each time a folder is opened. There is no index file.

### Clips

A clip is an ordinary note too. Its frontmatter says `type: clip`.

```markdown
---
type: clip
url: "https://notes.example/hooks"
title: "A hook is decided in the first 3 seconds"
clipped: 2026-12-01T10:24:00+10:30
---

# A hook is decided in the first 3 seconds

> The first sentence is a promise. If the second does not keep it, people leave.

[A hook is decided in the first 3 seconds](https://notes.example/hooks)
```

- The file is named `the day it was clipped, then the page's title.md`. A file with that name is not replaced: the new one becomes `… copy.md`.
- `clipped` is the local time when the page was clipped.
- Tokens and tracking parts were removed from `url` before it was saved (`access_token`, `utm_*`, `fbclid` and the like). `#heading` and `#t=1m30s` are kept.
- The quotation (the `>` lines) is the page's text written as plain characters.
- A file written by hand is listed in Clips too, as long as it has `type: clip`, an `http`/`https` `url` and `clipped`.

**Extracts.** What Browser's Extract button saves is a clip with one more key, `extract:`, that says what was read: `text`, `links`, `table` or `list` (the items picked with Pick similar items). The name, the place and the other keys are the clip's.

```markdown
---
type: clip
url: "https://news.example/"
title: "News of the day"
clipped: 2026-12-04T10:57:51+10:30
extract: links
---

# News of the day

[News of the day](https://news.example/)

- [First story](https://news.example/1)
- [Second story](https://news.example/2)
```

- After the heading and the link to the page comes the Markdown of what was read: the article (`text`), one line per link (`links`), Markdown tables (`table`, a line break inside a cell is `<br>`), or one list item per picked item with its lines under it (`list`).
- As in a clip's quotation, the page's text is written as plain characters (`[`, `<`, `#`, `|` and the like get a `\`) and every address is cleaned.
- At most 1 MB of Markdown. A longer extract is cut between two blocks, and its last line says `[The extract was cut here.]`.

**Posts clipped from X.** On X, every post has a Clip button at the end of its row of actions (reply, repost, like, …), in the Browser and in the SNS columns alike. One press saves that post as a clip with two more keys: `author` (the name and the handle) and `posted` (when it was posted, in your local time: as the page gives it, or else as the post's number holds it; posts from before November 2010 may have none).

```markdown
---
type: clip
url: "https://x.com/alice/status/1795936320123456789"
title: "Alice Example (@alice): First line of the post"
clipped: 2026-11-29T16:12:00+09:00
author: "Alice Example (@alice)"
posted: 2026-11-29T15:00:30+09:00
---

# Alice Example (@alice): First line of the post

> First line of the post
> second line https://example.com/real
> [The timeline showed only this much of the post.]

Reposted by Bob (@bob).

Quoting:

> > Carol (@carol)
> > The quoted post's text
> > [The quoted post](https://x.com/carol/status/42)

Pictures:

- [Picture 1](https://pbs.twimg.com/media/AAA?format=jpg&name=small)

The post has a video. The video itself was not saved.

Counts when clipped: 12 replies, 1 repost, 3,456 likes, 1,234,567 views.

[Alice Example (@alice): First line of the post](https://x.com/alice/status/1795936320123456789)
```

- `url` is the post's own address, always written as `https://x.com/<handle>/status/<number>`. The title names the author and starts the text.
- The quotation is the post's text as the page showed it, line breaks kept; a shortened link (`t.co`) is written as the address it stands for, cleaned like every address. When the timeline showed only part of the post ("Show more"), the quotation ends with `[The timeline showed only this much of the post.]`.
- Then, each only when the post has it: who reposted it into your timeline, the post it quotes (as a quotation inside a quotation, with its link), the addresses of its pictures (the pictures themselves are not downloaded), whether it has a video (not downloaded either), and the counts the page showed, as they were at that moment.
- A post is saved once. Pressing Clip on a post that is already in `clips/` writes nothing; the status bar names the file it is in. That is found by the post's number, so it holds also when the post was clipped from twitter.com or with other counts.
- To stop the buttons, turn off **Clip button on posts** in Settings. Pages opened after that have none.

### Posts

A post is also a Markdown file, with `type: post` in its frontmatter.

```markdown
---
type: post
title: Launch teaser
status: draft
date: 2026-12-05
platforms: [x, instagram]
campaign: Winter sale
assets: [media/teaser.png, media/clip.mp4]
from: clips/2026-12-01 A hook is decided in the first 3 seconds.md
---
The text every platform starts from.

## X
A shorter version for X. #launch

### Reply
The link, in the first reply: https://example.com/sale

## Instagram
### Reply
Link in bio.

## Review
Looks good. Shorten the X text a little.
```

- `status` is one of `idea`, `draft`, `review` (waiting for someone's yes), `ready`, `scheduled` (handed to a service that sends it later), `posted`. `date` is the day it goes out (`YYYY-MM-DD`). `platforms` lists where.
- Optional: `campaign` (a name the posts that belong together share), `assets` (files of the folder that go with the post, as paths inside the folder; they are referred to, never copied), `from` (the note or clip the post was made from). Each is written only when it has a value.
- Written by the app once your Postiz accepted the post (see [Posting through your own Postiz](usage.md#posting-through-your-own-postiz)), at the end of the frontmatter: `scheduled: 2026-12-15T12:00:00+09:00` (when it goes or went out, on your clock with its offset) and `postiz: [id, ...]` (the ids Postiz gave it, one per channel that accepted it). Unschedule takes both out again. No key and no address are ever written into a post.
- Everything before the first platform heading (`## X`, `## Instagram` and so on) or `## Review` is the base text; what is under a platform heading is that platform's own version. A platform without a version uses the base text.
- Under a platform heading, `### Reply` starts the first reply on that platform; it runs to the next `##` heading. A platform section with only a reply (as Instagram above) posts the base text.
- `## Review` holds a reviewer's notes. The app shows them read-only and never rewrites them.
- Ask for review writes `exports/review/<post name>.md`: the title, the day, the campaign, each platform's final text with its count, the replies, the file names, and an empty `## Review`. A taken name gets a number (`Launch teaser 2.md`); no file there is overwritten.
- The file is named after the title it was first given (`Launch teaser.md`, or `Launch teaser 2.md` if that is taken). Changing the title later does not rename the file.
- The app rewrites only the lines that changed. Keys it does not know, other headings and whatever else you wrote stay where they are.
- A file whose `type` is not `post` is not treated as a post and is not rewritten.

### Boards

Each `.json` file in `boards/` is one board, and the file's name is the board's name (the one you see first is `storyboard.json`). It is JSON with the items in the order they were drawn, one item per line, so a Git diff reads well.

```json
{
  "version": 1,
  "items": [
    {"id": 1, "type": "stroke", "color": "ink", "width": 2, "points": [[10, 12.5], [14, 18]]},
    {"id": 2, "type": "text", "color": "#E5484D", "size": 16, "at": [40, 60], "text": "Hook\nfirst 2 seconds"}
  ]
}
```

- `stroke` is a line drawn by hand (a list of points); `text` is text.
- `rect` and `ellipse` are a rectangle and an ellipse (`at` and `size`; `"fill": true` when filled). `line` and `arrow` are a straight line and an arrow (`from` and `to`).
- `image` is a picture and `card` is a note card. Both point to a file by its path inside the folder (`"path": "assets/a.png"`). The file itself is neither copied nor changed. A path that points outside the folder (`..`, `C:` and the like) is not read.
- The colour `ink` means "the theme's text colour": drawn light in the dark theme and dark in the light one. Any other colour is `#RRGGBB`.
- Items and fields of a kind this version does not know are written back as they were, not dropped.
- A file written by a newer version of the app can be looked at but not changed. A file that is not valid JSON is not opened and not overwritten.

### Converted files

[Convert / Compress](usage.md#convert--compress) writes into `exports/` of the open folder, whichever folder the source came from.

- The name is the source's name and the target: `clip discord.mp4`, `clip x.mp4`, `photo.webp`, `song.mp3`. A taken name gets a number (`clip discord 2.mp4`); a file that is there is never replaced.
- The source is only read: never changed, moved or removed.
- A result carries no metadata of its source: no place, device, dates, titles, comments or chapters, and no EXIF in a picture. Only the picture and the first sound are kept.
- While a job runs, its tries are made in a folder of its own, `exports/.convert-<numbers>/`, and only the finished result is moved out under its name. A cancelled or failed job removes that folder, and so does closing the app. If the app was killed, the folder stays; the next job in that folder removes it once it is an hour old (and only if it holds nothing but the job's tries).

## The rules that protect your files

What the app does to your files stays inside these limits.

| Rule | What it means |
|---|---|
| It stays inside the folder | Reads and writes happen only inside the folder you opened. Links and junctions are not followed out of it |
| Creating never replaces | If the name is taken, another name is used, or the app stops and says why |
| The Recycle Bin, not deletion | Removing a file only sends it to the system's Recycle Bin |
| A save cannot break a file | It writes a temporary file and then replaces the original. If the app stops halfway, the original is still there |
| Nothing is overwritten silently | If another program changed the same file, you are asked which one to keep |
| The file keeps its form | Line endings (LF / CRLF) and the BOM stay as they were when the file was opened |
| What cannot be read is left alone | A file that could not be opened, or is in a form the app does not know, is not rewritten |
| Too large is not opened | Text over 1 MB is not opened as a note |

## The app's settings (outside the folder)

| Place | What is in it |
|---|---|
| `%APPDATA%\marktr\state.json` | Sections and panes and their sizes, the notes and Browser tabs that were open, the last folder, the theme, the order of the social columns and where each SNS Columns pane's row starts, the switches of Settings |
| `%LOCALAPPDATA%\marktr\browser\profiles\main\` | Logins and cookies of Browser and SNS Columns. They belong to this app alone and are separate from your everyday browser |
| Windows' Credential Manager, a generic credential named `Marktr Postiz` | Your Postiz address (as the user name) and API key (as the secret), once you connect Postiz. Settings → Posting → Remove deletes it; so does deleting it in Windows' Credential Manager. A run with `--fresh` or `--state-file` keeps them in memory only |

- The app starts even if `state.json` is damaged: only the damaged part goes back to the default, and a file it could not use is copied to `state.json.bak`.
- To start again from the default layout, close the app and delete `state.json`. Your notes and clips are not affected.
- To remove every login, close the app and delete the `profiles\main` folder.

## Using it with Git and Obsidian

- **Git**: the folder you open can be kept in Git as it is. Clip addresses are cleaned and logins and cookies live outside the folder, so no key ends up in it.
- **Obsidian**: the same folder opens as an Obsidian vault. The app does not use the settings in `.obsidian` and does not rewrite them.
- **Other editors**: a file changed elsewhere shows up in the app at once. If the same note was edited in both at the same time, a strip asks which one to keep.

## When the app talks to the network

The app does not contact anything by itself. It sends no usage data and does not check for updates. Two things talk to the network:

- A page you opened in Browser or SNS Columns (the part that shows pages is Windows' WebView2).
- Your own Postiz, once you connected it, and only when you press Test connection, Load channels, Post now or Schedule... (after confirming), Unschedule or Refresh, or confirm moving a scheduled post on the calendar. What goes is the post's text for each channel and the platform's settings; the key goes only in the `Authorization` header. HTTPS only (plain HTTP only to this computer), and a redirect is never followed.

The contents of your notes, clips and boards are never sent anywhere.

Convert / Compress does not talk to the network either: it runs the ffmpeg installed on this computer. Its `Get ffmpeg` button only opens ffmpeg.org in your own browser.
