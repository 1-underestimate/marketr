# Usage

**English** | [日本語](usage.ja.md)

How the screen is laid out, and what each view does. Read it top to bottom, or look up only the part you need.

[Documentation home](../README.md) · Previous: [Getting started](getting-started.md) · [Keys](shortcuts.md)

**Contents**

- [The screen](#the-screen)
- [Sections: switch your workplace](#sections-switch-your-workplace)
- [Opening a view](#opening-a-view)
- [Arranging panes](#arranging-panes)
- [The file tree](#the-file-tree)
- [Notes](#notes)
- [Browser and clipping](#browser-and-clipping)
- [SNS Columns](#sns-columns)
- [Clips](#clips)
- [Storyboard](#storyboard)
- [Asset Library and Preview](#asset-library-and-preview)
- [Post Draft and Content Calendar](#post-draft-and-content-calendar)
- [The command palette](#the-command-palette)
- [Settings and themes](#settings-and-themes)
- [The bottom and right panels](#the-bottom-and-right-panels)
- [Not there yet](#not-there-yet)

## The screen

![The Story section: the file tree, a storyboard, a note](../../site/assets/shots/story.png)

```
┌──────────────────────────────────────────────────────────────────────┐
│ File  View  Post  Board  Browser  Window  Help        Marktr ⚙ ─ □ × │  menu bar
│ (1 Social) (2 Story) (3 Contents) (4 Research) +                     │  sections
├───┬────────────┬─────────────────────────┬───────────────────────────┤
│ ▤ │ folder     │ [ Storyboard ]          │ [ Hooks × ]  +            │  tabs
│ + │  boards    │                         │                           │
│ ✎ │  clips     │         pane            │          pane             │
│ … │  notes     │                         │                           │
├───┴────────────┴─────────────────────────┴───────────────────────────┤
│ ● Story · 2 panes                                Notes  v0.3.x  ▭ ▯  │  status bar
└──────────────────────────────────────────────────────────────────────┘
  ↑        ↑
  │        file tree
  navigation rail
```

| Name | What it is |
|---|---|
| **Section** | A round chip in the top row (Social, Story, Contents, Research). A workplace: each section keeps its own arrangement of panes |
| **Pane** | One card of the divided screen |
| **Tab** | The heading of a pane. Browser, Notes and SNS Columns panes can hold several tabs in one pane |
| **View** | The kind of thing a tab shows (Notes, Storyboard, Browser and so on) |
| **Navigation rail** | The narrow column at the far left: show or hide the file tree, a new tab, a button for each view |
| **Panel** | The areas that slide in from the bottom and the right (Log and others) |

Orange means "you are here": the chip of the current section, the frame and tab of the focused pane, and the current view in the navigation rail are orange.

## Sections: switch your workplace

A section swaps the whole arrangement of panes. Their order implies no workflow.

| To | Do |
|---|---|
| Switch | Click a chip, <kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>9</kbd>, or <kbd>Ctrl</kbd>+<kbd>Tab</kbd> (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> for the previous one) |
| Add one | The `+` in the row (up to nine) |
| Reorder | Drag a chip onto another chip |
| Close one | Window → Close Section. If it holds views, you are asked first. No file in your folder is removed |

By default Social comes first, so the app opens on the social columns.

## Opening a view

There are three ways in, and they all do the same thing.

1. **A new tab** (<kbd>Ctrl</kbd>+<kbd>T</kbd>, or the `+` in the navigation rail). An empty tab appears with a tile for each view you can open.
2. The buttons of the **navigation rail**, or the menus.
3. **Keys** (<kbd>Ctrl</kbd>+a digit) or [the command palette](#the-command-palette).

![A new tab: a tile for each view](../../site/assets/shots/newtab.png)

| View | Key | What you do there | Where its content lives |
|---|---|---|---|
| Notes | <kbd>Ctrl</kbd>+<kbd>1</kbd> | Write Markdown notes and link them | `.md` files in your folder |
| Storyboard | <kbd>Ctrl</kbd>+<kbd>2</kbd> | Draw on a board, with a script beside it | `boards/<name>.json`, `boards/<name>.md` |
| Asset Library | <kbd>Ctrl</kbd>+<kbd>3</kbd> | Find the folder's images, videos, audio and PDFs | read only |
| Content Calendar | <kbd>Ctrl</kbd>+<kbd>4</kbd> | Plan posts on a month | reads `posts/`, writes only the date |
| Post Draft | <kbd>Ctrl</kbd>+<kbd>5</kbd> | Write a post once and fit it to each platform | `.md` files in `posts/` |
| Browser | <kbd>Ctrl</kbd>+<kbd>6</kbd> | Look at pages, clip them and extract from them | clips and extracts go to `clips/` |
| SNS Columns | <kbd>Ctrl</kbd>+<kbd>7</kbd> | See your own feeds side by side | the order of columns is an app setting |
| Clips | (no key) | The list of pages you kept | reads `clips/` |
| Preview | (from the tree) | Show an image, a video, audio or a PDF | read only |

Views listed under "Coming later" in the lower row of a new tab are still sketches. Open one and a **Sketch** mark appears beside its title. As development goes on they move up to the tiles (for which views work right now, see 「今の状態」 in the [README](../../README.md)).

## Arranging panes

Opening a view splits the focused pane in half and puts the view there (left and right if the pane is wide, top and bottom if it is tall). If there is an empty tab, the view goes into it without a split.

| To | Do |
|---|---|
| Close a pane | The `×` on its tab, a middle click on its tab, or <kbd>Ctrl</kbd>+<kbd>W</kbd> |
| Swap two panes | Drag a tab onto another pane |
| Move a pane to another section | Drag its tab onto a section chip |
| Resize | Drag the gap between panes |
| Switch tabs inside a pane | <kbd>Ctrl</kbd>+<kbd>PageDown</kbd> / <kbd>Ctrl</kbd>+<kbd>PageUp</kbd> |
| Reorder tabs inside a pane | Drag a tab onto another tab of the same strip |

- A section holds up to eight panes. If a half would be smaller than 320×220, the pane is not split and a notice appears at the top right.
- The arrangement, the sizes, and the notes and Browser tabs that were open are saved and come back the next time you start.

## The file tree

The card on the left is the folder you opened. <kbd>Ctrl</kbd>+<kbd>B</kbd> shows or hides it.

- Click to open. Markdown and text open in Notes; images, video, audio and PDFs open in Preview.
- Right-click menu: New File, New Folder, Rename (<kbd>F2</kbd>), Duplicate, Move to Trash (<kbd>Delete</kbd>), Copy Relative Path, Reveal in File Explorer.
- Removing something only sends it to the Recycle Bin. There is no way to delete for good.
- New File does not add an extension. For a note, type a name such as `plan.md`.
- Entries ignored by `.gitignore`, and hidden files, are shown dimmed.
- When another program changes the folder, the tree follows at once.

Keyboard (while the tree has the focus): <kbd>↑</kbd> <kbd>↓</kbd> to move, <kbd>→</kbd> to open, <kbd>←</kbd> to close, <kbd>Enter</kbd> to open.

## Notes

A note is a Markdown file. The syntax is Obsidian's, so the same folder opens in Obsidian as it is.

![The graph of notes: notes are dots, links are lines](../../site/assets/shots/graph.png)

| To | Do |
|---|---|
| Make a note | <kbd>Ctrl</kbd>+<kbd>N</kbd> (`Untitled.md`, in the folder of the note that is open) |
| Switch between editing and the preview | <kbd>Ctrl</kbd>+<kbd>E</kbd> |
| Save now | <kbd>Ctrl</kbd>+<kbd>S</kbd> (it is saved anyway, 0.8 seconds after you stop typing) |
| Open by name | <kbd>Ctrl</kbd>+<kbd>P</kbd> (type a name that does not exist and a row offers to make it) |
| Search every note | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> (`tag:name`, `path:text` and `"a phrase"` work) |
| See the graph | <kbd>Ctrl</kbd>+<kbd>G</kbd> (press a dot and that note opens) |

**Linking.** `[[Note name]]` is a link to that note (`[[Note name|shown text]]` and `[[Note name#Heading]]` too). Click it in the preview and the note opens; if it does not exist yet, it is made and opened. Under a note, the notes that point to it (backlinks) are listed with the line the link is on.

**What is kept safe.**

- A save writes a temporary file and then replaces the note. If the app stops halfway, the old note is intact.
- Line endings and the BOM stay as they were in the file.
- If another program changed the same note and you have unsaved text, nothing is overwritten: a strip asks whether to load the file or keep yours.
- A checkbox clicked in the preview is written to the file.
- Files over 1 MB are not opened.

## Browser and clipping

A Browser pane is a real browser (WebView2, on Windows). Type an address or a search into the address bar. The `+` in the tab strip adds a page (up to 20 in one pane).

**Clipping** turns what you saw into a file.

1. Select the text you want to keep (with nothing selected, only the link to the page is kept).
2. Press **Clip** in the toolbar, or <kbd>Ctrl</kbd>+<kbd>D</kbd>.
3. `clips/2026-12-03 The page's title.md` is written. The same content also goes to the clipboard as Markdown.

Good to know about clips:

- A file with the same name is never replaced (the new one becomes `… copy.md`).
- Before saving, tokens and tracking parts are removed from the address (`utm_*`, `fbclid`, `access_token` and the like). Put the folder in Git and no key goes with it.
- The quotation is written as plain characters. Text from a page cannot add links, images or HTML to your note.
- The status bar says for five seconds that the clip was saved.
- With no folder open, the clip only goes to the clipboard.

**Extracting** keeps more of the page than a clip does: its article, its links, its tables, or one list on it.

1. Open the page and let it finish loading.
2. Press **Extract** beside Clip in the toolbar and choose one:
   - **Text**: the article as Markdown (headings, paragraphs, lists, quotes, code, tables). Menus, footers, side bars and hidden parts are left out. Links in the text keep their address.
   - **Links**: every visible link of the page, each address once, in page order.
   - **Table**: the page's tables as Markdown tables. With text selected, only the table it is in (or the one nearest to it).
   - **Pick similar items**: point at one item of a list (a search result, a product, a story). It gets an outline, and the items like it a dashed one. Click to keep them all. <kbd>Esc</kbd>, or **Cancel pick** in the toolbar, stops without saving. While you pick, your clicks do not reach the page.
3. The note is saved in `clips/` under the clip's name (`2026-12-04 The page's title.md`) and opens in a Notes pane beside the page. The status bar and the Log say what was saved.

The same four are in the Browser menu and in the command palette (Extract Text, Extract Links, Extract Table, Pick Similar Items); they read the focused Browser pane. They have no keys.

Good to know about extracts:

- Extract reads only the page you are looking at. It loads no other page, clicks nothing on the page, and takes no cookies or logins. A page that did not load cannot be extracted.
- When there is nothing of that kind (no article, no table), it says so and saves nothing. It needs an open folder.
- Text from the page is written as plain characters, and every address is cleaned the way a clip's is.
- A note keeps at most 1 MB of Markdown. A longer extract is cut between two blocks and ends with `[The extract was cut here.]`.
- Extract is in Browser panes, not in SNS columns. Unlike Clip, it puts nothing on the clipboard.

Logins and cookies stay in a profile that belongs to this app alone ([Folders and files](files.md)). You log in yourself.

## SNS Columns

A view that shows real sites such as Instagram, X and TikTok side by side. Each column is a browser of its own; you log in and you act. The app never posts or acts for you.

- A column is at least 340 px wide. As many are shown as fit in the pane; the rest come up when you click their tabs.
- The `+` in the tab strip adds a column (Instagram, X, TikTok, Threads, YouTube; up to six).
- A column's header has Clip, back, reload, home, and buttons that move the column left or right.
- A link that asks for a new window does not replace the column: it opens in a new tab of a Browser pane.
- Columns of a section you are not looking at go to rest after 30 seconds (to give memory back).

## Clips

The clips in `clips/`, newest first. Open it from a tile of a new tab, from the bottom of the navigation rail, or from Browser → Open Clips.

![Bottom right is Clips: title, site, day, the first two lines of the quotation](../../site/assets/shots/clips.png)

- The field at the top narrows the list by title, site and quotation (rows that contain every word you typed).
- Click a row and its note opens.
- The buttons at the right of a row open the original page in Browser, or copy the link as Markdown.
- An extract is listed like a clip. Where a clip shows its quotation, an extract shows what it holds: Extracted text, Extracted links, Extracted tables or Extracted items.

## Storyboard

A board to draw on, and a text area beside it. The board is the app's own: no WebView, no outside service.

| Tool | Key | How it works |
|---|---|---|
| Select | <kbd>V</kbd> | Click to select, drag to move. Drag from an empty spot to select what you enclose. <kbd>Shift</kbd> adds to the selection. <kbd>Delete</kbd> removes. Drag the handles of a selection to resize |
| Pen | <kbd>P</kbd> | Drag for a line. A click alone is a dot |
| Rectangle / ellipse | <kbd>R</kbd> / <kbd>O</kbd> | Drag to draw. <kbd>Shift</kbd> gives a square / a circle. With the fill button on, the inside is filled lightly in the same colour |
| Line / arrow | <kbd>L</kbd> / <kbd>A</kbd> | Drag to draw. <kbd>Shift</kbd> keeps to steps of 45 degrees. Selected, each end has a handle |
| Text | <kbd>T</kbd> | Click where it should go and type. <kbd>Enter</kbd> is a new line; <kbd>Esc</kbd> or a click outside finishes |
| Eraser | <kbd>E</kbd> | Drag: whatever it touches is removed whole |

| To | Do |
|---|---|
| Undo / redo | <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> (up to 200 steps) |
| Duplicate / copy / paste | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> / <kbd>Ctrl</kbd>+<kbd>C</kbd> / <kbd>Ctrl</kbd>+<kbd>V</kbd> (pasting works on another board too) |
| Nudge the selection | Arrow keys (1 px), <kbd>Shift</kbd>+arrow keys (10 px) |
| Scroll up and down / left and right | Wheel / <kbd>Shift</kbd>+wheel |
| Zoom | <kbd>Ctrl</kbd>+wheel (10 % to 400 %) |
| Grab and move the board | Drag while holding <kbd>Space</kbd>, or drag with the middle button |
| Back to 100 % / fit everything | The zoom button at the bottom left / the button next to it |

- Five colours, three widths (which are also the text sizes). The first colour draws in the theme's text colour, so a board drawn in the dark theme still reads in the light one.
- **Images**: the image button opens a list of the folder's images over the board (search it by name). Choose one and it is placed in the middle of what you see. The file is not copied: the board points to it by its path in the folder. If the file is missing or cannot be read, a frame with the path is shown.
- **Note cards**: the note-card button lets you choose a note and place it as a card. It shows the title and the first few lines (and the site, for a clip); a double click opens the note. This is how a page you looked up and clipped gets onto the board.
- **Several boards**: press the board's name, right of the tab, and the list of boards opens. Switch to another board, make one with `New board...`, or rename with `Rename...` (not if a board of that name exists).
- The board is saved to `boards/<name>.json` and the text area to `boards/<name>.md`, about half a second after a change. The board you see first is `storyboard`.
- No folder and no file is made until you draw or write something.

## Asset Library and Preview

**Asset Library** lays out the folder's images, videos, audio and PDFs as a grid of thumbnails. It only reads files; it writes nothing.

- The top row: search by name and folder, sort (Newest / Name), thumbnail size, and a filter by kind (All, Images, Video, Audio, PDF).
- Click to select; the bottom line shows the path, size and date. A double click or <kbd>Enter</kbd> opens the file in Preview. The arrow keys move the selection.
- Right-click: Open, Reveal in File Explorer, Copy Relative Path, Copy as Markdown (an image becomes `![](path)`).

**Preview** shows a file inside a pane: video (mp4, m4v, webm, mkv), audio (mp3, wav, m4a, flac, ogg, opus), PDF and images. It starts stopped and silent. This view is not connected to the network and can only show files of the open folder.

## Post Draft and Content Calendar

A post is a Markdown file in `posts/` in your folder. You write it once, fit it to each platform and choose the day it goes out.

**The app does not post, schedule or notify.** Copy puts the text on the clipboard; you paste it into each service and post it yourself.

### Post Draft

The list of posts and a search on the left, the chosen post on the right (a narrow pane shows one or the other).

| To | Do |
|---|---|
| Start a draft | New draft. No file is made until you type a title or some text |
| Change the status | The four buttons: idea / draft / ready / posted |
| Choose the day | The date field (`×` removes the date) |
| Choose platforms | The switches for Instagram, X, TikTok, Threads and YouTube. A tab appears for each platform you turn on |
| Write a version for one platform | "Write a version for …" on that platform's tab. A platform without a version uses the base text as it is |
| Go back to the base text | "Use the base text" |
| Take the text out | Copy (the text of the tab you are looking at goes to the clipboard) |
| Mark it as done | Mark as posted (the status becomes posted, and the date becomes today if there was none) |

Under the text you see the count against the limit (as `397 / 280`) and the number of hashtags. Past the limit the colour changes and the tab gets a dot. Nothing is cut and nothing stops you.

| Platform | Limit | How it is counted |
|---|---|---|
| X | 280 | Kanji, kana and full-width characters count 2; a URL counts 23 whatever its length; an emoji counts 2 |
| Instagram | 2,200 characters, 30 hashtags | One visible character counts 1 |
| TikTok | 2,200 characters | The same |
| Threads | 500 characters | The same |
| YouTube | Title 100, description 5,000 | The first line is the title, the rest the description |

Changes are saved by themselves after half a second. Only the lines that changed are rewritten in the file.

### Content Calendar

A month (weeks start on Monday). Previous / Today / Next move through the months.

- Each day shows its posts as chips (title, the colour of the status, marks of the platforms). The colours: idea grey, draft yellow, ready blue, posted green.
- Click a chip and the post opens in Post Draft.
- Click an empty part of a day and a new draft for that date is started.
- Drag a chip to another day and the day changes (only the `date` line of the file is rewritten).
- Posts without a date are listed under "No date" beside the month. You can drag from there to a day and from a day to there.

## The command palette

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>. Everything the app can do is here, whether or not it is in a menu.

- Typing narrows the list by fuzzy match (commands that contain your characters in order remain; case does not matter).
- <kbd>↑</kbd> <kbd>↓</kbd> to choose, <kbd>Enter</kbd> to run, <kbd>Esc</kbd> to close.
- The key of each command is shown at the right of its row, which also makes this the place to learn keys.

## Settings and themes

The gear in the title bar, or <kbd>Ctrl</kbd>+<kbd>,</kbd>.

![Settings (the dark theme)](../../site/assets/shots/settings.png)

| Item | What it does |
|---|---|
| Theme | Orange black (Dark) and orange white (Light). View → Toggle Light or Dark Theme switches too |
| Stretch section tabs | The section chips share the whole row |
| Names in the navigation rail | The rail shows names next to the icons |
| View buttons in the navigation rail | The rail has a button for each view (without them, only Files and New Tab) |
| Developer mode | Features for experts. Off by default; turning it on first explains what can happen |

All of them are saved and stay the same the next time you start.

## The bottom and right panels

| Panel | How to show it | What is in it |
|---|---|---|
| Bottom | <kbd>Ctrl</kbd>+<kbd>J</kbd>, or the button at the right end of the status bar | **Log**: what the app did and what went wrong, newest first. Terminal and Convert Queue are still empty frames |
| Right | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>B</kbd>, or the button at the right end of the status bar | AI and Collab are still empty frames. Developer, while Developer mode is on |

When you cannot tell what happened, look at the Log first.

## Not there yet

The main things:

- Structured scripts (scenes, shots), and exporting a board.
- The content of the views in the "Coming later" row.
- The content of the AI panel, browser extensions, a Japanese interface.
- macOS.

The exact list, and the operations nobody has yet checked by hand, are in the [README](../../README.md) under 「今の状態」 and 「まだ無いもの」 (in Japanese). Where the product is going is in [the map](../map/README.md) (in Japanese).
