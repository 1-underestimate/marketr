# Lane `publish`: post to every platform at once, or schedule, through the user's Postiz

Read `.lane/rules.md` first. This lane may change `crates/app` and `crates/app-core`. It is the one lane allowed to talk to a network, and only as described here: the rule in `.lane/rules.md` against network requests stands for everything else.

## The decision behind this lane

The owner decided (2026-12-03) that the app posts for the user after all: to several platforms at once, now or at a set time. It does so **through Postiz**, a scheduling service the user runs themselves or subscribes to (https://postiz.com, public API documented at https://docs.postiz.com). Postiz holds the connections to X, Instagram, TikTok, YouTube, Threads and the rest, and keeps the schedule; the app hands it a post. So:

- The app sends something only when the user presses a button that says so, after a confirmation that lists what goes where and when.
- The app never drives a web page to post, never posts through a platform's own API, never sends messages or replies by itself.
- The user's Postiz address and API key are the user's. The key lives in the Windows Credential Manager, never in a file, a log, an error message or the saved layout.
- Postiz itself is AGPL: use its HTTP API as documented; copy none of its code.

Read first: the public API pages of the Postiz documentation (fetch them; do not trust memory for paths, headers, field names or limits, and say in the report which pages you used and on what date), `crates/app-core/src/posts.rs` with its tests and `crates/app/src/shell/post_draft.rs`, `post_doc.rs`, `calendar.rs` (the Post Draft and Calendar views this builds on), `crates/app/src/shell/settings.rs` and "型 C" in `docs/map/build.md` (how a setting is added), `crates/app/src/shell/overlays.rs` (`confirm`), `crates/app/src/shell/status_note.rs` (the status-bar message), and `crates/app/src/convert_run.rs` if it is in your tree (how the app runs a child process without a shell).

Another lane, `post-flow`, is changing the Post Draft view and `posts.rs` at the same time (campaigns, assets, a first reply, a review step, the statuses `review` and `scheduled`). Keep your changes to those two files small and local: one row in the view, and what Part A says in the model. Everything else goes in new files.

Do the parts in order; each ends with the tests green. If you run out of budget, stop at the end of a part.

## Part A. Posting as data (pure, tested, no network)

- In `crates/app/src/publish.rs`: what is handed over (for each chosen channel: the text, the files, optionally a first reply), when (`Now` or a date and time with the user's time zone turned into what the API wants), and a trait for the thing that takes it (`list channels`, `upload a file`, `create a post`, `delete a post`, `read the state of posts`), with a fake implementation for tests and for the screen checks. Results are plain data: per channel, accepted with an id, or refused with the service's message.
- Mapping: a Postiz channel names its platform; map those names to the app's platform ids (`crates/app/src/social.rs`, `SITES`). A channel whose platform the app does not know is listed under its own name and can still be chosen. Several channels of one platform: the post picks which (default: the first by name).
- What the app cannot supply: some platforms need settings on each post (a YouTube title and visibility, TikTok privacy, an Instagram post type). Build from the documentation the settings each platform requires; fill what the post file already has (YouTube's title is the post's first line, as the counting rule in `posts.rs` has it), and where a required setting cannot be filled, the channel is shown as `Needs options set in Postiz` and is not sent to. Never guess a privacy setting.
- In the post file (`crates/app-core/src/posts.rs`, small additions): the status `scheduled` if the other lane has not added it; `scheduled: <date and time>`; and `postiz: [id, ...]`. Unknown keys are already kept. A function sets these and nothing else in a file, with the stamp check.
- Requests and responses of the Postiz API as Rust types with the JSON they turn into and come from, tested against examples copied from the documentation (kept in the test file with the page they came from).
- The API's rate limit, as the documentation states it: counted locally, so the app says `Postiz allows N requests an hour; next one at HH:MM` instead of sending a request that will be refused.

## Part B. Talking to Postiz

- No new crate. Two ways are open with what is already there; choose one and say why: Windows' own HTTP client through `windows-sys` (WinHTTP; the system's certificates), or `curl.exe`, which ships with Windows, run as a child process with its arguments as a list and the key passed on standard input (`--config -`), never on the command line. Whichever you choose: HTTPS only, except for `localhost` and `127.0.0.1` (a self-hosted Postiz on the same machine); a time limit on every request; responses over a sane size refused; redirects to another host refused; everything off the UI thread.
- The key: stored and read with the Windows Credential Manager through `windows-sys` (the owner approved `windows-sys` for the app crate; it is already in `Cargo.lock`; enable only the features you use and check that `Cargo.lock` gains no new package). Behind `cfg(windows)` with a fallback that says posting is not available on this system.
- Nothing is sent at start-up or in the background. The only requests are: `Test connection` (lists channels), a post the user confirmed, `Unschedule`, and `Refresh` (reads the state of the posts that have Postiz ids). Each is logged in the Log panel without the key and without the post's text.

## Part C. On screen

- **Settings**, a group `Posting`: the Postiz address (empty by default, with a hint showing the cloud address and a self-hosted one), the key (a password field; shown only as set or not set once saved; `Remove` deletes it from the Credential Manager), `Test connection` (lists the channels found, or says in plain words what failed and what to check). Before the first key is saved, a notice the user confirms once: what connecting means (posts you choose to send, with their text and files, go to your Postiz and from there to your accounts; nothing is sent until you press; the app does not see your platform passwords).
- **Post Draft**, one new row above the hand-posting row, shown only when Postiz is connected: the post's chosen platforms with the channel each will use, then `Post now` and `Schedule...` (a date and time, not in the past). Both open a confirmation that lists each channel, the length of its text, the files, and when; its button names the action (`Post to 3 channels now`, `Schedule for Dec 5, 10:00`). Platforms without a channel, or needing options, are listed as not included, with the reason.
- After the service accepts: the post's status becomes `posted` or `scheduled`, the ids and the time are written to its file, the status bar says so. A refusal for some channels and not others is shown per channel, and the file records only what was accepted. Sending the same post again asks first, naming when it went out.
- A scheduled post shows `Scheduled for ...` with `Unschedule` (asks first; removes it in Postiz, then clears the keys and sets the status back to `ready`). `Refresh` updates posts whose scheduled time has passed to `posted`, or shows the service's error for them.
- **Calendar**: scheduled posts carry a small clock mark; dragging a scheduled post to another day asks whether to move it in Postiz as well, and does both or neither.
- With no connection, the row is absent and the app behaves exactly as before.

## Checking

- Tests: everything in Part A; the request builder and the response reader of Part B against canned text; the confirmation's list; that the key never appears in a log line, an error text or a serialised struct (a test that formats every error and searches for the key).
- A small local stand-in for Postiz for the screen checks (a script under `.lane/` that listens on `127.0.0.1`, answers the documented endpoints from canned JSON, and records what it received): with it, show at most eight screenshots: Settings with the notice and the channels found; the row in a post; the confirmation for `Post now` to three channels; the result with one channel refused; a scheduled post and `Unschedule`; the Calendar's clock mark; the light theme. In the report, show what the stand-in received for one post (the key redacted) beside the documentation's example.
- **You cannot check against a real Postiz**: you have no instance and no key, and you must not create accounts or ask the owner's. Say so plainly at the top of the report, and list exactly what the owner should try first with their own Postiz: test connection, a post to one channel as a draft or far in the future, then unschedule.
