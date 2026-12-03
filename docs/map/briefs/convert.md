# Lane `convert`: Convert / Compress becomes real

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`.

Convert / Compress is a sketch today (`converter` in `crates/app/src/views.rs`, and the "Convert Queue" dock panel in `crates/app/src/docks.rs` / `views::render_panel`). Make it the place where the user shrinks or converts a video, a sound or an image from the open folder so it fits where it is going: a Discord upload, X, Instagram, TikTok, or a size they choose.

The work is done by **ffmpeg, which the user installs themselves**. The app does not bundle it, download it, or call any service. Read first: `crates/app/src/developer.rs` and `crates/app/src/shell/developer.rs` (how the app looks for an external tool on the machine and shows whether it is installed, without starting anything), `crates/app/src/viewer.rs` (`classify`), `crates/app/src/shell/log_view.rs` and `applog.rs` (the Log panel), `crates/app/src/docks.rs` (dock panels), and `crates/app/src/shell/storyboard.rs` for a recent pane with state of its own. `ffmpeg -version` works on this machine (8.1); `ffprobe` comes with it.

**The logic follows Flect** (decided earlier: `memory/decisions.md`, the entries about the compress and convert tool). Flect is an open-source compressor, https://github.com/Ko7ayuki/Flect, Apache-2.0, Copyright 2026 Konayukiw, tag `flect-1.2` (commit `9caf61b`). Clone it for reading only into `.lane/ref/flect` (do not build or run anything from it, do not copy it into the repository) and port its rules as Rust pure functions with tests: how it picks the video and audio bitrate for a size (Video/Compress: Draft, Bitrate, Profile, Pipeline), its resolution and frame-rate steps when a file cannot fit, its encoder profiles, and its detection of hardware encoders (Encoder/Hardware: NVENC, Quick Sync, AMF) with a CPU fallback. The CPU fallback must not assume libx264: read what the installed ffmpeg offers (`ffmpeg -hide_banner -encoders`, off the UI thread, cached), so the code works with an LGPL build too. Images go through ffmpeg (WebP, JPEG), not an image-quantising library. Every file with ported logic starts with a comment naming Flect, its licence, its copyright line, the tag, and that it was rewritten in Rust and changed; `THIRD_PARTY_NOTICES.md` at the repository root lists Flect with the Apache-2.0 notice (the one file outside `crates/` this lane may write). The report says what was ported, file by file, and what was not and why.

Do the parts in order; each ends with the tests green.

## Part A. Planning a conversion (pure, tested)

- **Presets** in one table, each with a comment saying where its numbers come from and that such limits change: Discord (10 MB, the free upload limit), X video (MP4, H.264 + AAC, up to 1920x1200, up to 512 MB and 140 s), Instagram Reel (MP4, 1080x1920, H.264 + AAC), TikTok (MP4, 1080x1920), GIF, MP3 (audio only), WebP and JPEG for images, and Custom (target size in MB, longest side in pixels, format).
- From what `ffprobe` reports about a file (duration, size, width, height, streams) and a preset, a **plan**: the output container and codecs, the scale (never upscaling, even dimensions), and for a size target the video bitrate that fits (`target bits / duration`, less the audio, with a margin), with a floor under which the plan says the file cannot reasonably fit and suggests a lower resolution instead of producing mush.
- The plan turns into the **exact ffmpeg arguments** as a list of strings (never one string through a shell): two-pass for a size target, `-movflags +faststart` for MP4, `-n` so nothing is ever overwritten. File names are passed as their own arguments, so no name can become an option or be split (a name starting with `-`, spaces, quotes, Japanese).
- The output goes to `exports/` in the open folder, named from the source and the preset (`clip discord.mp4`), with a number added when the name is taken. The source is never changed or removed.
- Reading ffmpeg's progress lines (`-progress pipe:1`) into a fraction done, and ffprobe's JSON into the facts above. Tests for all of it with canned ffprobe output and progress text: no test runs ffmpeg.

## Part B. Running it

- A queue held by the shell: jobs run one at a time on a background thread as child processes of the app, without a console window, never through a shell. Each job shows its file, its preset, its progress and what it became (done with the new size and the saving, failed with the last lines ffmpeg wrote, cancelled). `Cancel` stops the process and removes the partial output and the two-pass log files. Closing the app stops the running job the same way.
- ffmpeg is found the way Developer tools are (the PATH), looked up off the UI thread. Not found: the view says so, with what to install and a `Check again` button. Nothing is downloaded.
- Finished and failed jobs are written to the Log panel.

## Part C. The view and the queue panel

- **Convert / Compress** (the pane): a `Choose files...` button (the system's file picker; several files) and the files dropped on the pane from Explorer if GPUI gives external drops here (look for `ExternalPaths` in the GPUI source under `~/.cargo/registry`; if it is not simple, leave drops out and say so). Each chosen file shows what ffprobe found (duration, size, dimensions). The presets as a row of choices; Custom opens its three fields. Before starting, the plan in plain words: `1080p -> 720p, about 9.6 MB, MP4`. `Add to queue` starts it.
- **Convert Queue** (the dock panel) lists the jobs with their progress bars, `Cancel`, and for a finished one `Show in folder` and `Open` (Preview pane). The pane shows the same list under its controls.
- Empty states that say what to do: no folder open; ffmpeg not installed; nothing queued.

`PaneKind::Converter` becomes built (`is_built`, the test with both lists, a summary that says what it is now); the sketch leaves `views.rs`, and the Convert Queue panel is no longer a sketch in `docks.rs`.

## Checking on screen (at most eight screenshots)

Make a short test video and a sound in your scratch folder with ffmpeg itself (`ffmpeg -f lavfi -i testsrc=duration=8:size=1920x1080:rate=30 -f lavfi -i sine=duration=8 ...`), then show: the pane with the file's facts and a plan, a job running with its progress, the finished job with its sizes, the output in `exports/` (list the folder and give `ffprobe`'s numbers for the result in the report: it must be under the target size and play), a cancelled job leaving nothing behind, the not-installed state (run your copy with a PATH that has no ffmpeg), the light theme.
