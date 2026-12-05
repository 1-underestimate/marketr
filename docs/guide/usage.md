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
- [Convert / Compress](#convert--compress)
- [Post Draft and Content Calendar](#post-draft-and-content-calendar)
- [Search Everything](#search-everything)
- [The command palette](#the-command-palette)
- [Settings and themes](#settings-and-themes)
- [Your own browser extensions (Developer mode)](#your-own-browser-extensions-developer-mode)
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
| **Tab** | The heading of a pane. Browser and Notes panes can hold several tabs in one pane. In SNS Columns, each column's header is its tab |
| **View** | The kind of thing a tab shows (Notes, Storyboard, Browser and so on) |
| **Navigation rail** | The narrow column at the far left: show or hide the file tree, a new tab, a button for each view, and at the bottom the guide (these pages) |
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

There are three ways in.

A plain click on a rail button, a <kbd>Ctrl</kbd>+digit key and the palette's Open commands **go to the view if it is already open**: in this section it gets the focus (the most recently used one if there are several); if only another section has it, that section comes to the front and the status bar says where. Only when it is open nowhere does a new one open. A small dot under a rail button means that view is open in this section (orange: it has the focus).

To choose **where** a view goes: hold <kbd>Alt</kbd> and click, or right-click, a rail button for *Go to Open One*, *Open Here*, *Open to the Right*, *Open Below* and *Open in New Tab*; or drag the button onto a pane and drop it on one of five areas (left, right, top, bottom: a new pane on that side; middle: replace that pane's view). Dragging a pane's tab shows the same areas.

Content Calendar, Analytics, Clips, Asset Library, Guide and Convert / Compress open once per section: asking for a second one goes to (or moves) the one there is. A section holds at most six panes (Settings → Layout → *Panes per section*, 4 to 8); past that the app opens nothing and says why. Nothing is ever closed for you.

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
| Convert / Compress | <kbd>Ctrl</kbd>+<kbd>9</kbd> | Shrink or convert a video, a sound or a picture for where it is going, with the ffmpeg you installed | results go to `exports/` |
| Preview | (from the tree) | Show an image, a video, audio or a PDF | read only |
| Guide | <kbd>F1</kbd> | Read these pages inside the app (also Help → Guide, and the `?` at the bottom of the navigation rail) | built into the app; works offline |

Views listed under "Coming later" in the lower row of a new tab are still sketches. Open one and a **Sketch** mark appears beside its title. As development goes on they move up to the tiles (for which views work right now, see 「今の状態」 in the [README](../../README.md)).

## Arranging panes

Opening a view splits a pane in half and puts the view there. If there is an empty tab, the view goes into it without a split. Panes go **side by side first**, because almost everything here is read from top to bottom:

1. The focused pane splits left and right, if both halves stay wide enough for their views.
2. Otherwise the widest pane that can, does.
3. Only when no pane has room for another column does a pane split top and bottom (the focused one first, else the tallest).
4. With no room for that either, a pane still splits left and right, down to 320 px wide.

"Wide enough" is 320 px for views you read down (Browser, SNS Columns, Notes, Clips, Post Draft, Preview, Guide, the empty tab) and 520 px for views that need breadth (Storyboard, Content Calendar, Asset Library, Convert / Compress, Analytics). On a wide window, four views opened one after another stand as four columns; on a narrower one, two sit side by side and the next two stack.

To lay the panes out yourself, click the pane count at the left of the status bar (`Story · 4 panes`), or use Window → Arrange, or the command palette (type `Arrange`):

| Command | What it does |
|---|---|
| Columns | Every pane of the section side by side, in reading order, equal widths |
| Rows | Every pane stacked, equal heights |
| Grid | Rows and columns as even as the count allows, columns first (four panes: two by two; three: two above one) |
| Turn Split (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>R</kbd>) | The split that holds the focused pane turns: side by side becomes stacked, and back. Both sides keep their share |
| Even Out | Every split of the section back to equal shares |

- The menu on the status bar marks the arrangement the section has now.
- Arranging moves the panes and nothing else: each keeps its view, its tabs, its page (no reload) and the focus.
- A layout you choose may be narrower than the app would pick, down to 240×160 per pane. Past that nothing changes, and the status bar says why and what to do, for example "Four columns need a wider window. Widen it or close a pane."
- When a pane closes and two are left stacked across a wide window, they turn side by side, unless you chose that shape yourself (Rows, Turn Split).
- Views that scroll (the note preview, the Calendar, a new tab's tiles) go back to the top after Columns, Rows or Grid, as they do after a split or a close.

| To | Do |
|---|---|
| Close a pane | The `×` on its tab, a middle click on its tab, or <kbd>Ctrl</kbd>+<kbd>W</kbd> |
| Swap two panes | Drag a tab onto another pane |
| Move a pane to another section | Drag its tab onto a section chip |
| Resize | Drag the gap between panes |
| Switch tabs inside a pane | <kbd>Ctrl</kbd>+<kbd>PageDown</kbd> / <kbd>Ctrl</kbd>+<kbd>PageUp</kbd> |
| Reorder tabs inside a pane | Drag a tab onto another tab of the same strip |

- A section holds up to eight panes. When no pane can be halved without going under 320×220, a view you open takes the place of the focused pane's view, and a new tab is refused with a notice at the top right.
- The arrangement, the sizes, and the notes and Browser tabs that were open are saved and come back the next time you start.
- A pane moved to another section (dragging its tab onto a section chip) brings what it holds: a Browser's tabs and pages (they do not reload), a Notes pane's tabs and open notes with their unsaved text, and the other views too.
- If the saved layout cannot be read right now (another program has it open, or there is no permission), the app starts from the default layout for that run and saves nothing, so the saved layout is left as it was; the Log says so. A layout file that was read but is unusable is kept as a time-stamped backup, and the newest five are kept.

## The file tree

The card on the left is the folder you opened. <kbd>Ctrl</kbd>+<kbd>B</kbd> shows or hides it.

- Click to open. Markdown and text open in Notes; images, video, audio and PDFs open in Preview.
- Right-click menu: New File, New Folder, Rename (<kbd>F2</kbd>), Duplicate, Move to Trash (<kbd>Delete</kbd>), Copy Relative Path, Reveal in File Explorer.
- Removing something only sends it to the Recycle Bin. There is no way to delete for good.
- Before a file or folder goes to the Recycle Bin, any note open under it is saved first. If one cannot be saved (its file changed on disk, or the save failed), nothing is moved and a notice says why.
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
- When a note with unsaved text closes (its tab, the folder, quitting) and its file cannot take the text — it changed on disk, it was deleted, or the save failed — the text goes to a new file beside it, `<name> (unsaved <date> <time>).md`, created without replacing anything. If the folder itself is gone, it tries the folder's root, then the app's own data folder. The Log and a notice name the file.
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

**Clipping one post on X** keeps that post without opening it. On x.com, in a Browser pane and in an SNS column alike, every post has a Clip button at the end of its row of actions (reply, repost, like, …), in the grey of the row's icons.

1. Press the Clip button under the post. Once the file is written its icon turns into an orange check mark (the button keeps its size, so the row does not move).
2. `clips/2026-12-04 Alice (@alice) The first words.md` is written: the post's address, who wrote it and when, its text, the addresses of its pictures, a quoted post, who reposted it, and the counts as they were at that moment (the shape is in [Folders and files](files.md#clips)).
3. The status bar says `Clipped @alice's post to clips/….md.`

- A post is saved once. Pressing Clip again on the same post writes nothing; the status bar names the file it is already in.
- A post's clip does not go to the clipboard, and needs an open folder.
- The button only reads its post and adds itself to the page. It presses nothing on the page, loads nothing and reads no cookies. The page cannot press it for you.
- A page could put something over the button so that your press on that thing lands on the button. All that can happen is a clip of a post on that page, and the status bar always says when a clip was saved (delete the file to undo it).
- **Clip button on posts** in Settings → Browser turns the buttons off (on by default). Pages opened after that have none; a page already open keeps its buttons until it loads again.
- Only X has these buttons for now.

**The engagement score** shows beside each post's Clip button on x.com: a small grey number such as `0.20`. It is worked out from the counts the post shows (replies, reposts, likes, views), the length of its text, its pictures or video and the author's verified mark, with the formula of the X Score extension. Point at it to see what it is. A post you clip keeps it: `score: 0.20` in the note's frontmatter, and after the counts line.

- If the X Score extension is installed in the app (Settings → Extensions), its badge shows instead and the app adds no second number.
- **Engagement score on posts** in Settings → Browser turns it off (on by default).

**Hiding ads on X**: promoted posts (marked "Ad" or "プロモーション") are taken out of x.com timelines in the app. Only their place in the timeline is hidden; the app presses nothing on them and blocks nothing.

- The Log panel says how many were hidden on a page when you leave it (`Hid 3 promoted posts on a page of x.com.`).
- **Hide ads on X** in Settings → Browser turns it off (on by default). A page already open keeps its ads hidden until it loads again.
- Ads on other sites are not hidden by the app. For them, add an ad blocker you trust (for example uBlock Origin Lite) under Settings → Extensions.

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

- A column is at least 340 px wide. As many are shown as fit in the pane.
- The pane has one row on top, and its cells are the columns' tabs: each column that shows has its cell directly above it, as wide as the column, with the site's mark and name, Back, Reload, Home, `⋯` and `×` (close the column). In the focused pane, the selected column's cell has an orange line along its top: <kbd>Ctrl</kbd>+<kbd>D</kbd> and the column commands act on that column. Clicking a cell, or into a column's page, selects that column; nothing moves.
- Columns that do not fit are small grey marks at the end of the row, on the side where they are: left of the first cell for the columns to the left, right of the last cell for those to the right. Point at one to see its name; click it to bring that column into view (the row slides as little as it can).
- `⋯` opens a menu for its column: Clip Page, Move Left, Move Right, Reload, Close Column. In a narrow cell, Back, Reload and Home are in this menu too.
- Drag a cell or a grey mark onto another to change the order. A middle click on a cell closes its column.
- The `+` at the right end of the row adds a column (Instagram, X, TikTok, Threads, YouTube; up to six); the button after it closes the pane. With no columns, the pane says what it is for and has an Add Column button.
- The command palette also has Next Column, Previous Column, Move Column Left, Move Column Right and Close Column (no keys). <kbd>Ctrl</kbd>+<kbd>PageDown</kbd> / <kbd>Ctrl</kbd>+<kbd>PageUp</kbd> select the next / previous column.
- Where each pane's row starts is saved with the layout, so the same columns show at the next start.
- A link that asks for a new window does not replace the column: it opens in a new tab of a Browser pane.
- Columns of a section you are not looking at go to rest after 30 seconds (to give memory back).

## Clips

The clips in `clips/`, newest first. Open it from a tile of a new tab, from the last of the view buttons in the navigation rail, or from Browser → Open Clips.

![Bottom right is Clips: title, site, day, the first two lines of the quotation](../../site/assets/shots/clips.png)

- The field at the top narrows the list by title, site, quotation and label (rows that contain every word you typed).
- **Newest** / **Score** beside the field switches the order: newest first, or the highest engagement score first (clips without a score come last). A post's row shows its score after the day (`score 0.20`).
- Click a row and its note opens. <kbd>Ctrl</kbd>+click adds a row to the selection or takes it out; <kbd>Shift</kbd>+click selects every row from the last one chosen. <kbd>↑</kbd> / <kbd>↓</kbd> move the selection.
- The buttons at the right of a row open the original page in Browser, or copy the link as Markdown.
- **Right-click** a row for its menu. It acts on every selected clip (the one you right-clicked, if it was not selected):
  - **Open Note** (<kbd>Enter</kbd>), **Open Page in Browser**, **Edit** (the note's Markdown in Notes, the cursor where its frontmatter ends). These three wait for one clip.
  - **Copy Link as Markdown**, **Copy Address**, **Copy Text** (the post's text, or what you had selected on the page). Several clips are copied one under the other.
  - **Put on Board**: a card of each clip on the board open in this section (a Storyboard pane). Greyed when no board is open.
  - **Labels...**: the labels used in the folder's clips, each with a box (a dash means only some of the selected clips have it). Click boxes, type a new label in the field, then <kbd>Enter</kbd> or Apply.
  - **Show in File Tree**, **Rename...** (<kbd>F2</kbd>; the title turns into a field, <kbd>Enter</kbd> renames, <kbd>Esc</kbd> keeps the name).
  - **Delete** (<kbd>Delete</kbd>): asks first, with how many clips, then moves their notes to the Recycle Bin.
- The same actions are in the command palette as **Clips: ...**, acting on the selected clips. The <kbd>Menu</kbd> key and <kbd>Shift</kbd>+<kbd>F10</kbd> in the list open the palette.
- **Labels** are written into the note's frontmatter as Obsidian reads them (`tags: [idea, competitor]`, or the form the note already had); nothing else in the file changes. A note whose frontmatter cannot be read is left as it is, and the status bar says so. Labels show as small chips on the rows. When clips have labels, a row of them sits above the list: click one to show only the clips that have it, several to need all of them, again to clear. Search Everything finds clips by their labels too.
- An extract is listed like a clip. Where a clip shows its quotation, an extract shows what it holds: Extracted text, Extracted links, Extracted tables or Extracted items.
- There is no dragging a clip onto a board yet: use Put on Board.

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

## Convert / Compress

Shrinks or converts a video, a sound or a picture so it fits where it is going. The work is done by **ffmpeg, which you install yourself** (on Windows, `winget install Gyan.FFmpeg` in a terminal, or a build from ffmpeg.org; ffprobe comes with it). The app does not bundle or download it, and nothing is sent anywhere. Without it, the view says so and offers `Check Again`; if it is still not found after installing, restart the app, which reads the `PATH` it was started with.

- **Choosing files**: `Choose Files...` (several at once), files dropped on the view from File Explorer, or `Add <name>` for the file open in Preview. Each file shows what ffprobe found (length, size in pixels, size on disk) and, for the chosen target, the plan in plain words, such as `1080p, about 8.7 MB, MP4`. "About" is an estimate; the real size is shown once it is made.
- **Where it is going**: Discord (under 10 MB), X (MP4, up to 1920x1200 and 140 seconds), Instagram Reel and TikTok (MP4, up to 1080x1920), GIF (15 frames a second, at most 640 wide), MP3 (the sound alone), WebP and JPEG (a picture; of a clip, its first frame), and Custom (a size in MB, a longest side in pixels, a format). Sites change their limits; these are the ones they gave in late 2026.
- A file that cannot fit says why instead of being made badly: too long for the size, a still picture for a video target, no sound for MP3, already under the size.
- **Encode on**: the CPU (with the H.264 encoder your ffmpeg has), or a graphics card whose test encode passed on this computer (NVIDIA NVENC, Intel Quick Sync, AMD AMF). If the card fails, the same step runs again on the CPU.
- `Add to Queue`: one job runs at a time, with its progress. `Cancel` stops ffmpeg and removes what it had written. A finished job shows the result's real size and how much smaller it is, with `Show in Folder` and `Open`; a missed size target is said in the warning colour. What became of each job also goes to the status bar and the Log. The **Convert Queue** panel (bottom) shows the same jobs.
- **What a result leaves behind**: the source's metadata (place, device, dates, titles, comments), its chapters, any other tracks (more sound tracks, subtitles, data tracks) and a photo's EXIF. Only the picture and the first sound are kept. A phone clip's quarter turn and the colour tags stay, as they belong to the picture.
- **Where results go**: `exports/` in the open folder, named from the source and the target (`clip discord.mp4`, `photo.webp`). A taken name gets a number (`clip discord 2.mp4`); nothing is overwritten. The source is only read.
- Closing the app stops a running job and removes what it wrote. If the app is killed, Windows ends ffmpeg with it.

## Post Draft and Content Calendar

A post is a Markdown file in `posts/` in your folder. You write it once, fit it to each platform and choose the day it goes out.

**The app posts nothing by itself.** It gets everything ready; you press Post. Copy puts the text on the clipboard, and Open shows the platform's own page for writing a post (with the text already in it where the platform allows); you read it there and press the platform's Post button yourself. The app never types into or clicks on a page. If you connect your own Postiz, the app can also hand it a post, but only when you press Post now or Schedule... and confirm what goes where and when (see [Posting through your own Postiz](#posting-through-your-own-postiz)).

### Post Draft

The list of posts and a search on the left, the chosen post on the right (a narrow pane shows one or the other).

| To | Do |
|---|---|
| Start a draft | New draft. No file is made until you type a title or some text |
| Change the status | The buttons: idea / draft / review / ready / posted (scheduled shows only on a post that has it) |
| Choose the day | The date field (`×` removes the date) |
| Group posts | The campaign field beside the date. The `⌄` next to it lists the campaigns already used in the folder. The list of posts and the calendar can show one campaign (the tag button above them) |
| Choose platforms | The switches for Instagram, X, TikTok, Threads and YouTube. A tab appears for each platform you turn on |
| Write a version for one platform | "Write a version for …" on that platform's tab. A platform without a version uses the base text as it is |
| Go back to the base text | "Use the base text" |
| Write the first reply | On a platform's tab, open "Reply" under the text. It has its own count. For a link you want under the post rather than in it |
| Add pictures and videos | Files → Add... lists the folder's pictures, videos, sounds and PDFs; click one to add it (click again to take it out). The `×` on a file takes it out of the post. Files are referred to, never copied. A file that is no longer in the folder shows in the warning colour |
| Take the share marks out of a link | When a link carries a mark a share button added (`igshid`, `si`, `fbclid` and the like), a line under the text says so; Clean takes those marks out and leaves the rest of the address. Ctrl+Z brings them back |
| Tag links for a campaign | On a platform's tab of a post with a campaign: Add UTM shows each link before and after (`utm_source=<platform>&utm_medium=social&utm_campaign=<campaign>`); "Add the tags" applies it to that platform's text and reply only. A link that already has a `utm_` tag is left alone |
| See what to look at first | "Before it goes out" lists it: over the limit, no day, a file not in the folder, a link with share marks, a link with a password, a key or a token, the same text posted on the same platform in the last 30 days. It informs; it never stops you. Setting the status to Ready says how many there are |
| Post on one platform by hand | The row on that platform's tab: Copy text → Open X (the platform's page for a new post, in its SNS column when the section has one, else in a Browser tab) → Copy reply → Show files (the folder, with the first file selected) → Mark as posted |
| Open every platform at once | Open all: each chosen platform's page in a Browser tab of its own, the first platform's text on the clipboard. Pressing Post on each is your step |
| Ask someone to look at it | Ask for review: the status becomes review and the post is written out to `exports/review/<post name>.md` (a number is added if the name is taken; nothing is overwritten), with an empty `## Review` section for their notes. Approve makes it ready. Notes under `## Review` in the post itself show read-only |
| Post it again later | On a posted post, Plan again...: choose a day and "Make the draft". A new draft with the same texts, replies, files and campaign; `from:` points to the old post |
| Take the text out | Copy (the text of the tab you are looking at goes to the clipboard) |
| Mark it as done | Mark as posted (the status becomes posted, and the date becomes today if there was none) |

X, Threads and Bluesky take the text in the address of their page; Instagram, TikTok and YouTube do not (Instagram opens its home page, TikTok and YouTube their upload pages), so paste the text there. A text too long for an address, or one with a link that carries a password, a key or a token, is not put in the address: the page opens empty and the text goes on the clipboard instead.

**Settings → Posts → "Posts need approval before they go out"** (off by default): when it is on, Open all, Mark as posted, Post now and Schedule... ask first unless the post is Ready.

Under the text you see the count against the limit (as `397 / 280`) and the number of hashtags. Past the limit the colour changes and the tab gets a dot. Nothing is cut and nothing stops you.

| Platform | Limit | How it is counted |
|---|---|---|
| X | 280 | Kanji, kana and full-width characters count 2; a URL counts 23 whatever its length; an emoji counts 2 |
| Instagram | 2,200 characters, 30 hashtags | One visible character counts 1 |
| TikTok | 2,200 characters | The same |
| Threads | 500 characters | The same |
| YouTube | Title 100, description 5,000 | The first line is the title, the rest the description |

Changes are saved by themselves after half a second. Only the lines that changed are rewritten in the file.

### Posting through your own Postiz

[Postiz](https://postiz.com) is a scheduling service you run yourself or subscribe to. It holds the connections to your accounts (X, Threads, Bluesky, LinkedIn and more) and keeps the schedule. Once you connect it, the app can hand it a post, now or at a time you choose; Postiz posts it then, and the app does not need to be open.

New to Postiz? [Posting with Postiz](postiz.md) explains, step by step, how to get one, where its key is, how to connect it, and what each message means.

> **Nobody has checked this against a real Postiz yet.** It was built from Postiz's public API documentation and checked only against a small stand-in on this computer. Try it first in the order below, with a post that does no harm if it goes out.

**First steps, in this order:**

1. Settings → Posting: your Postiz address and API key (in Postiz: Settings → Developers, under Your API key; see [Your API key](postiz.md#your-api-key)), Connect..., read the notice and confirm. Then Test connection: your channels should be listed.
2. Take a post for one platform only (X, for example). Schedule... it far in the future (next month) and confirm. In Postiz's own calendar, check that it is there at the right time, with the right text and account.
3. Back in the app, Refresh: it should say "waiting for its time".
4. Unschedule, and check in Postiz that it is gone.
5. Only then use Post now.

| To | Do |
|---|---|
| Connect | Settings → Posting: the address (cloud: `https://api.postiz.com/public/v1`; your own: `https://<your domain>/api/public/v1`; how to find yours is in [Your own Postiz](postiz.md#your-own-postiz)) and the key, then Connect.... Before the first key a notice says what connecting means. The address and the key are kept in Windows' Credential Manager and nowhere else (not in a file, the saved layout or the Log). Remove deletes them |
| See your channels | Test connection (Settings), or Load channels in a post. Nothing is asked of Postiz at start-up or in the background |
| See where a post goes | The Postiz row of a post (only while connected): each of the post's platforms with the channel it will use. Several accounts on one platform: click the chip for the next. Channels of platforms the app does not know (Bluesky, LinkedIn and others): click to add them to this post |
| Send it now | Post now. A confirmation lists each channel with the length of its text, when, what "Before it goes out" found and what is not included; its button names the action ("Post to 3 channels now") |
| Send it later | Schedule...: a day and a time on your clock (not in the past), then the same confirmation ("Schedule for Dec 15, 12:00") |
| Ask whether it went out | Refresh: per channel, out, waiting for its time, or refused by the platform with its reason. When every channel is out, the post becomes posted |
| Take a scheduled post back | Unschedule (asks first): it is deleted in Postiz, and the post is ready again |
| Move a scheduled post | Drag its chip to another day on the calendar: the app asks whether to move it in Postiz too, and does both or neither |

- Only what Postiz accepted is written into the post's file: the status (posted or scheduled), `scheduled:` and `postiz:` (see [the files](files.md#posts)). A channel Postiz refuses shows its reason, and the others still go.
- A post that went out before asks before it is sent again. A scheduled post is not sent again: unschedule it or move it.
- Some platforms need settings the app cannot fill (Instagram: post or story; YouTube: who can see it; TikTok: who can watch; Reddit, Pinterest and others). They are listed as "needs options set in Postiz" and not sent. A platform that needs a picture or a video is not sent without one. X goes with "Replies: everyone", which Postiz requires; the confirmation says so.
- **A post's files and first replies do not go through Postiz yet.** The confirmation lists them under "Not included". Add them in Postiz, or post that one by hand.
- The app counts its requests to stay under Postiz's limit (30 an hour, the lower of the two figures in Postiz's documentation) and says when the next one can go.
- Requests use HTTPS (plain HTTP only to this computer), never follow a redirect, and are made only when you press one of the buttons above.
- Without a connection the row is not there, and Post Draft works as before.

### Content Calendar

A month (weeks start on Monday). Previous / Today / Next move through the months.

- Each day shows its posts as chips (title, the colour of the status, marks of the platforms). The colours: idea grey, draft yellow, review purple, ready cyan, scheduled blue, posted green.
- The tag button beside the month shows the posts of one campaign (it appears once a post has a campaign).
- Click a chip and the post opens in Post Draft.
- Click an empty part of a day and a new draft for that date is started.
- Drag a chip to another day and the day changes (only the `date` line of the file is rewritten).
- A post scheduled in Postiz carries a small clock. Dragging it to another day asks whether to move it in Postiz too; without a connection it does not move.
- Posts without a date are listed under "No date" beside the month. You can drag from there to a day and from a day to there.

## Search Everything

<kbd>Ctrl</kbd>+<kbd>K</kbd> from anywhere, or File → Search Everything.... One box finds what is in the open folder and in the app, and takes you there. <kbd>Ctrl</kbd>+<kbd>K</kbd> again or <kbd>Esc</kbd> closes it.

| It finds | By | <kbd>Enter</kbd> takes you to |
|---|---|---|
| Notes | name and text (the line that matched is shown) | the note in Notes, the cursor at that line |
| Clips | title, address and text | the clip's note |
| Posts | text, campaign and status | the post in Post Draft |
| Boards | name, and the text beside the board | the board in Storyboard |
| Files | name: pictures, videos, PDFs and the rest | the file, the way the file tree opens it |
| Open | the sections, and the pages open in Browser tabs (title and address) | that section, that page |
| Guide | page titles (in English and Japanese) and headings | that page of the Guide, at the heading |
| Commands | name, shown with its key | runs the command |

- Every word you type has to appear, in any order, as part of the text; case does not matter. Japanese needs no spaces: 発表 finds 新アプリ発表の段取り.
- Full-width and half-width letters are not the same (ＡＢＣ does not find abc, ｶ does not find カ), and hiragana does not find katakana. Search in Notes matches the same way.
- With nothing typed, the box lists what you opened lately in this run of the app, then the notes changed most recently.
- The chips under the field narrow it to one kind: All, Notes, Clips, Posts, Files (boards are here too), Commands, Guide. <kbd>Tab</kbd> and <kbd>Shift</kbd>+<kbd>Tab</kbd> step through them, or click one. Typing `>` first shows only commands.
- <kbd>↑</kbd> <kbd>↓</kbd> to choose, <kbd>Enter</kbd> or a click to go there.
- When nothing matches, one row offers Search in Notes... with the same words.
- If what you chose was moved, renamed or deleted after the search found it, the status bar says so and nothing opens.
- It only reads: nothing in your folder changes, and nothing new is written to disk.

Not searched yet: the text drawn on a board (its name and the text beside it are), the inside of files that are not notes (the text of a PDF, a `.txt`), the pages of SNS Columns, and single settings (the Settings... command is found). What you opened lately is forgotten when the app closes.

While a Browser page has the keyboard, <kbd>Ctrl</kbd>+<kbd>K</kbd> still opens this box, so a site's own <kbd>Ctrl</kbd>+<kbd>K</kbd> does not reach the page. <kbd>Alt</kbd>+<kbd>Space</kbd> opens the box too, but only when no other program holds that key: launchers such as PowerToys Run or Flow Launcher usually take <kbd>Alt</kbd>+<kbd>Space</kbd> for the whole system, and then the app never sees it. Where the app does get it, <kbd>Alt</kbd>+<kbd>Space</kbd> no longer opens the window's system menu. While a Browser page has the keyboard, only <kbd>Ctrl</kbd>+<kbd>K</kbd> opens the box.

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
| Posting | Your Postiz address and API key, Test connection and the channels it found (see [Posting through your own Postiz](#posting-through-your-own-postiz)). The address and the key live in Windows' Credential Manager, not with the other settings |
| Posts need approval before they go out | Open all, Mark as posted, Post now and Schedule... ask first unless the post is Ready |
| Developer mode | Features for experts. Off by default; turning it on first explains what can happen |
| Extensions | Only while Developer mode is on: extension folders of your own that run in the app's browser (see [Your own browser extensions](#your-own-browser-extensions-developer-mode)). The settings scroll when they are taller than the window |

All of them are saved and stay the same the next time you start.

## Your own browser extensions (Developer mode)

An extension you wrote yourself, or one you trust, can run in the app's browser: in Browser tabs and in SNS columns. You add a folder that is already on your disk (an unpacked extension, the folder with its `manifest.json`), and it stays where it is. The app never downloads, installs, updates or bundles an extension, and has no store.

1. Turn on Developer mode (Settings, Developer).
2. At the bottom of Settings, under **Extensions**, press **Add Folder...**. Before the first folder the app tells you what an extension can do (below); go on with **Choose a Folder...**.
3. Pick the folder that holds `manifest.json`. If the folder you pick has exactly one such folder inside it (a downloaded archive often unpacks like that), the inner one is added.
4. Read the row. If it says **Takes effect after restart**, close the app and open it again.

What the app tells you before the first folder: an extension can read and change every page in this app's browser, including pages you are signed in to. The app does not check what an extension does: add only extensions you wrote yourself or trust. Some sites' terms restrict tools that change their pages.

Each row shows the extension's name and version, its folder (cut in the middle; point at it for the whole path), a switch and its state:

| State | What it means |
|---|---|
| Running | Loaded and switched on. A page that was open before shows it after a reload |
| Off | Switched off: it does not run. What it saved is kept |
| Loads with the first page | No page has opened yet; it loads before the first one |
| Takes effect after restart | The browser started without extensions (Developer mode was off, or no folder was switched on). Close the app and open it again |
| Applying... | A change is being made in the running browser |
| Not loaded | The folder or the browser refused it; the reason is under the row |
| The folder is missing | The folder is gone. **Remove** takes it off the list |

- **Open** shows the extension's popup (or its options page) in a small window of its own, so you can change its settings. An extension with both also gets **Options**.
- The switch stops or starts it while the browser runs. Pages that are already open show the change after **Reload Pages**.
- **Remove** asks first, then takes the folder off the list. The folder on your disk is never touched. If the browser is running the extension, the settings it saved in the app's browser are deleted with it; the question says which case it is.
- The same folder twice is refused.
- Turning Developer mode off switches every extension off at once and keeps the list. From the next start the browser runs without extensions, as before.
- With Developer mode off, or with no folder switched on, the browser starts exactly as it does without this feature.

What an extension cannot do here:

- There is no toolbar button for it: use **Open**.
- A window the extension opens by itself (a new browser window, its options page opened from its own code) is not handled.
- A download the extension starts by itself does not go through the app's download rule; WebView2 saves it in its own default folder.
- Previews of your own files never run extensions: they use a separate browser profile.
- If this computer's WebView2 is too old for extensions, or older than the extension asks for, the row says so. Updating the Microsoft Edge WebView2 Runtime fixes it.

## The bottom and right panels

| Panel | How to show it | What is in it |
|---|---|---|
| Bottom | <kbd>Ctrl</kbd>+<kbd>J</kbd>, or the button at the right end of the status bar | **Log**: what the app did and what went wrong, newest first. **Convert Queue**: the jobs of [Convert / Compress](#convert--compress). Terminal is still an empty frame |
| Right | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>B</kbd>, or the button at the right end of the status bar | AI and Collab are still empty frames. Developer, while Developer mode is on |

When you cannot tell what happened, look at the Log first.

## Not there yet

The main things:

- Structured scripts (scenes, shots), and exporting a board.
- The content of the views in the "Coming later" row.
- The content of the AI panel, a Japanese interface.
- macOS.

The exact list, and the operations nobody has yet checked by hand, are in the [README](../../README.md) under 「今の状態」 and 「まだ無いもの」 (in Japanese). Where the product is going is in [the map](../map/README.md) (in Japanese).
