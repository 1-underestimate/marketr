# Getting started

**English** | [日本語](getting-started.ja.md)

Build from source, start the app, and make your first note and your first clip.

[Documentation home](../README.md) · Next: [Usage](usage.md)

## What you need

| Thing | Notes |
|---|---|
| Windows 10 or 11 (64-bit) | Not checked on any other system. The browser, the social columns, and video, audio and PDF display work on Windows only |
| Rust | Install it with [rustup](https://rustup.rs/). The code uses edition 2024, so 1.85 or later (development is checked on 1.98). On Windows, Rust also needs the Visual Studio C++ build tools that rustup points you to |
| WebView2 Runtime | Used by Browser and SNS Columns. Windows 11 has it from the start. If no page shows on Windows 10, install it from Microsoft's download page |
| Git | To get the source |

The app does not need Node.js (only the script that makes a sample folder, and the website's tools, use it).

## Build and start

```powershell
git clone https://github.com/1-underestimate/marketr.git
cd marketr
cargo run -p app
```

- The first build takes several minutes (it builds GPUI, the rendering foundation). Later builds are fast.
- For a fast executable, use `cargo run -p app --release`.
- The version is shown at the right of the status bar and in Help → About.

### Open a sample folder

To see a screen with something in it right away, make a sample folder and open it (it is the folder in the photographs on these pages).

```powershell
node site/tools/shots/make-ws.mjs $env:TEMP\Sample-project
cargo run -p app -- --fresh --section 2 --folder $env:TEMP\Sample-project --open-file notes/Hooks.md
```

- `--fresh` neither reads nor writes the saved layout. Use it when you are only trying things.
- `--section 2` opens the Story section. Without it the Social section comes first and loads three social sites.
- The script does not write into a folder that already has something in it (only with `--force` does it empty the folder and make it again).

## The first five minutes

### 1. Open a folder

<kbd>Ctrl</kbd>+<kbd>O</kbd>, or "Open Folder" in the tree on the left. It can be a new empty folder or the Obsidian vault you already use. The app never rewrites `.obsidian`.

The folder is remembered and opens again the next time you start.

### 2. Write a note

<kbd>Ctrl</kbd>+<kbd>N</kbd> makes a new note (`Untitled.md`) and you can type straight away. It is saved by itself 0.8 seconds after you stop typing.

Write `[[the name of a note]]` to link to another note. If no note has that name yet, it is made when you click the link in the preview. <kbd>Ctrl</kbd>+<kbd>E</kbd> switches between editing and the preview.

### 3. Look at a page and clip it

<kbd>Ctrl</kbd>+<kbd>6</kbd> opens Browser. Type an address or a search into the address bar. Select the text you want to keep and press **Clip** in the toolbar (<kbd>Ctrl</kbd>+<kbd>D</kbd>): the selected text and a link to the page become a note named `clips/2026-12-03 The page's title.md`.

A clip is an ordinary note, so it shows up in search and in the graph, and `[[...]]` links to it.

### 4. Draw a storyboard

<kbd>Ctrl</kbd>+<kbd>2</kbd> opens Storyboard: a board to draw on and a text area beside it (side by side in a wide pane, one above the other in a narrow one). <kbd>P</kbd> is the pen, <kbd>T</kbd> is text, <kbd>V</kbd> selects and moves.

### 5. When in doubt, the command palette

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> lists everything the app can do. Type to narrow it down, <kbd>Enter</kbd> to run. The key for each command is shown at the right of its row.

![The command palette](../../site/assets/shots/palette.png)

## When something goes wrong

| What happened | Where to look |
|---|---|
| Browser or SNS Columns shows nothing | Whether the WebView2 Runtime is installed |
| You cannot tell what happened | <kbd>Ctrl</kbd>+<kbd>J</kbd> shows the bottom panel; choose the **Log** tab. It lists what the app did and what went wrong, newest first |
| The layout looks broken | `cargo run -p app -- --fresh` shows the default layout. The saved one is `%APPDATA%\marktr\state.json` ([Folders and files](files.md)) |
| It uses a lot of memory | Every column of the Social section is a browser of its own. Close the columns you do not use with the × on their tabs |

## Read next

- [Usage](usage.md): the screen, and what each view does.
- [Keys](shortcuts.md)
- [Folders and files](files.md): what is saved where.
- [Posting with Postiz](postiz.md): connecting your own Postiz, for posting from the app.

Inside the app, <kbd>F1</kbd>, Help → Guide or the `?` at the bottom of the navigation rail opens these pages.
