# Contributing

**English** | [日本語](CONTRIBUTING.ja.md)

The way in for people who write and fix Marktr's code. The same rules hold for people and for AI workers.

> Where things stand: the repository is still private. The code is licensed under MIT OR Apache-2.0 ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)), and a contribution is taken under the same two licences unless you say otherwise. The four files ported from Flect stay under Apache-2.0 with their notice ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)); a change to one of them keeps that header.

## Read first

| Order | Document | What you learn | Time |
|---|---|---|---|
| 1 | [docs/architecture.md](docs/architecture.md) | How the code is divided, how data flows | 10 min |
| 2 | [docs/map/README.md](docs/map/README.md), sections 2 to 4 (Japanese) | What is being built and how to choose | 10 min |
| 3 | [CLAUDE.md](CLAUDE.md) (Japanese) | The rules: what is never built, commits and versions | 5 min |
| 4 | For the work at hand: [design.md](docs/map/design.md) (the screen), [build.md](docs/map/build.md) (code), [features.md](docs/map/features.md) (feature designs), all in Japanese | | as needed |

AI workers read [AGENTS.md](AGENTS.md) before anything else.

## Setup

You need the same things as in [Getting started](docs/guide/getting-started.md) (Windows, Rust, the WebView2 Runtime).

```powershell
cargo run -p app -- --fresh --folder <a folder for testing>   # start (reads and writes no saved layout)
cargo test -p app -p app-core -p web-pane                     # tests
cargo check -p app                                            # look at the warnings
```

- When you start the app to try something, pass `--fresh` and `--folder`. Without them it uses the saved layout and the folder that was open last.
- `Dummy-project/` is the owner's real data. Reading it is fine; never write to it in a test.
- Do not run `cargo fmt` (`crates/app` is not formatted, so the whole of it would change). Match the style of the file you are in.

## Code conventions

| Rule | What it means |
|---|---|
| Logic has tests | Pure logic goes in `crates/app-core` (anything about files) or `crates/app/src/*.rs`, with tests that need no window. The screen goes in `crates/app/src/shell/`, kept thin |
| Values live in `ui.rs` | No size, gap, corner radius or colour is written into code. Each is a named constant that reads in both the dark and the light theme |
| The name lives in `branding.rs` | Never write the product's name as a string (it is provisional and will change) |
| Commands go in the registry | Whatever appears in a menu, on a key or in the palette is added to `commands.rs`. An `id`, once chosen, never changes |
| Never block the UI thread | Disk work, starting processes and heavy computation run on background threads |
| Never damage files | No overwriting, the Recycle Bin instead of deletion, nothing written outside the folder, files that cannot be read are left alone |
| No talking to the network unasked | New code makes no network request except where a brief says so in so many words (handing a post the user pressed and confirmed to the Postiz the user connected) |
| No new dependencies | Do not add a crate that is not in `Cargo.lock`. If you think one is needed, ask before adding it |
| Copied code | Only from MIT, Apache-2.0 or BSD projects, saying where it came from. Never from GPL, AGPL or LGPL projects, nor from Zed's own code |
| Text on screen | English for now. Short; buttons start with a verb |

## What is never built

The rules themselves are in [CLAUDE.md](CLAUDE.md), under 「禁止事項」. This is the gist.

- The app driving a web page to post, automatic replies or direct messages, automating the purchase or the running of accounts.
- Sending a post is built in one fixed shape only: handing a draft to the Postiz the user connected, or opening a platform's official composer with the text filled in. Something is sent only when the user pressed the button for it and confirmed what goes where and when.
- Pay-per-use APIs, API keys of ours built in, sending usage data.
- Anything that makes an account look like someone else. Anything that gets past a site's detection or defences (there is no design and no brief for it; the owner has set it aside).
- A browser engine of our own.
- Writing secrets (keys, tokens, passwords) to files or logs.

## Before you hand it in

1. `cargo test -p app -p app-core -p web-pane` passes.
2. `cargo check -p app` shows no new warning.
3. If you changed the screen, start the app and look with your own eyes: the dark theme, the light theme and a small pane (320×220).
4. You can say yes to every line of the list in section 11 of [design.md](docs/map/design.md).

To check the screen, use [`tools/ui-check/post.ps1`](tools/ui-check/post.ps1). It sends clicks and keys only to the app's own window, so the mouse and keyboard of whoever is using the machine do not move.

```powershell
# always copy the built app.exe somewhere else and run the copy
tools\ui-check\post.ps1 -Exe <the copy> -OutPrefix <start of the output names> `
  -Steps @("wait:2000", "click:30,250", "shot:1") `
  -AppArgs @("--fresh", "--folder", "<a folder for testing>")
```

## Commits and versions

- Commits are small and each one works. The message says what changed and why (for example: `docs: lanes that show web pages need a temp folder of their own; always pass --folder`).
- The version is in one place: `[workspace.package] version` in the root `Cargo.toml`. Every push raises the last number by one and gets a tag of the same number (in the form `v0.3.35-beta`).
- What you decided goes into [memory/decisions.md](memory/decisions.md), with the date and the reason.
- When what works has changed, update 「今の状態」 in [README.md](README.md).

## Working in parallel

Two people writing in the same working folder break each other's build with half-written code. Each piece of work gets a branch and a working copy (a git worktree) of its own.

```
.worktrees/<name>/     the working copy of branch lane/<name>
```

How to make one, how the build folder is shared and how work is merged are in sections 5 and 6 of [build.md](docs/map/build.md); the lanes running now are in [lanes.md](docs/map/lanes.md).

## Reporting

Keep what you checked apart from what you did not. Never write "works" for "probably works". Say which attempts failed. Whoever reads the report next will decide on the strength of it.
