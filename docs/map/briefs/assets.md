# Lane `assets`: the Asset Library becomes real

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`.

The Asset Library tab is a sketch today (`assets` in `crates/app/src/views.rs`: a search box, a tags box and fifteen boxes named "Thumbnail"). Make it the place where the user sees and finds the images, videos, sounds and PDFs of the open folder. Read first: `crates/app/src/viewer.rs` (`classify`, `FileKind`), `crates/app/src/shell/mod.rs` (`open_file`), how `crates/app/src/shell/file_tree/` lists a folder off the UI thread and follows the disk (`FileTreeEvent::DiskChanged`), `crates/app-core/src/workspace.rs` (`list_dir`, `Entry`) and `rules.rs` (what the tree hides), and `crates/app/src/shell/social.rs` / `log_view.rs` for lists in this codebase.

## What to build

- **Finding the files.** Walk the open folder off the UI thread and collect the media files (images, video, audio, PDF by `viewer::classify`), skipping what the file tree hides plus `.git`, `.obsidian`, `node_modules` and `target`. Follow the disk: files added, renamed or removed show up without a restart. A very large folder must not hang or eat memory: cap the walk (say 20,000 files seen, 5,000 assets kept) and say in the view that the list was cut. The walk and its rules are pure logic with tests against temporary folders.
- **The grid.** Thumbnails in a grid that fills the pane's width, only the rows in view drawn. An image shows itself (cover fit, GPUI's `img`); a video, a sound or a PDF shows its kind's icon on a quiet tile with its extension. Under each: the file name (ellipsis in the middle or at the end) and nothing else.
  - Three thumbnail sizes (small, medium, large) with a control in the top bar.
  - Do not decode what is not in view. Say in the report what happens with a folder of hundreds of large photos: what you measured (memory of your app copy before and after scrolling through them) or could not measure.
- **The top bar.** A search field (by name and by folder path, as the user types), kind filters (All, Images, Video, Audio, PDF) with the count of each, and a sort (Newest, Name).
- **Using an asset.**
  - A click selects it and shows a line at the bottom: path inside the folder, size, and when it changed.
  - A double click, or Enter, opens it in a Preview pane (`Shell::open_file`).
  - A right click: Open, Reveal in File Explorer, Copy Relative Path, Copy as Markdown (`![](path)` for an image, `[name](path)` for the rest, the path encoded so spaces and brackets survive).
  - Arrow keys move the selection through the grid while the view has the focus.
- **Empty states** that say what to do: no folder open (with a button that runs Open Folder); no media in the folder (`Put images or videos in this folder and they show here.`); nothing matches the search.
- The "Tags" box of the sketch is not built: there are no tags yet. Do not fake it.

`PaneKind::Assets` becomes built (`is_built`, the test with both lists, a summary that says what it is now), and the old sketch leaves `views.rs`.

## Checking on screen (at most eight screenshots)

Make a scratch folder with a few dozen small image files (generate PNGs in different colours with a script, some in subfolders, some with Japanese names and spaces), a couple of empty `.mp4`, `.mp3` and `.pdf` files, and show: the grid at each size, a search, a kind filter, the selected asset's line, the context menu, the light theme, the empty states, a narrow pane.
