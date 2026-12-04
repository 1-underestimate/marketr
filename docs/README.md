# Marktr documentation

**English** | [日本語](README.ja.md)

Marktr (a provisional name) is a local-first desktop app for carrying what you looked up, by hand, to the shape of a post. Social feeds, a browser, Markdown notes and a storyboard sit side by side in one window, and everything you make is a file in a folder of your own.

![The Story section: a storyboard on the left, a note on the right](../site/assets/shots/story.png)

## Using it

| Read | What is in it | Time |
|---|---|---|
| [Getting started](guide/getting-started.md) | What you need, building and starting, the first five minutes | 5 min |
| [Usage](guide/usage.md) | How the screen is laid out, and what each view does | 15 min |
| [Keys](guide/shortcuts.md) | Every keyboard shortcut on one page | when you need one |
| [Folders and files](guide/files.md) | What is saved where, and in what form | 5 min |
| [Posting with Postiz](guide/postiz.md) | Getting a Postiz, connecting it, trying it safely, what each message means | 10 min |

The same pages are inside the app: <kbd>F1</kbd>, Help → Guide, or the `?` at the bottom of the navigation rail. They are built into it, so they match the version you run and need no connection.

## Building it

| Read | What is in it |
|---|---|
| [Architecture](architecture.md) | Crates, modules, how data flows, the rules of the design |
| [CONTRIBUTING](../CONTRIBUTING.md) | Setup, tests, code conventions, commits and versions |
| [The map](map/README.md) (Japanese) | Where the product is going and how to choose (`design.md` for looks, `build.md` for how to build, `features.md` for feature designs) |
| [Decisions](../memory/decisions.md) (Japanese) | What was decided, when and why |
| [Requirements](../REQUIREMENTS.md) (Japanese) | Concept, technology, data design, milestones |

The exact list of what works today and what does not is in the root [README](../README.md), under 「今の状態」 (in Japanese). Where these pages and that list disagree, the README is right.

## Three promises

No feature breaks these.

1. **Light.** It starts at once and answers the moment you type. The heavy part (a WebView) is used only for the browser and the social columns.
2. **Made for hands.** The strength is not AI. It is that a person can touch things directly and make something.
3. **Files are the truth.** What you make is Markdown and JSON in the folder you opened, readable without the app. The app does not talk to the network unless you press something (the browser showing a page you opened, and your own Postiz when you press a button for it).

Not built: the app driving a web page to post for you, automatic replies or direct messages, automated operation of an account, paid APIs built in. The app sends a post only to a Postiz you connected yourself, after you press Post now or Schedule... and confirm what goes where and when; otherwise you post by hand from each platform's own page. Nobody has checked the Postiz path against a real Postiz yet ([try it safely first](guide/postiz.md#try-it-safely-first)). The rules themselves are in [CLAUDE.md](../CLAUDE.md), under 「禁止事項」.

## Status

- Beta. Checked on Windows only.
- There is no installer yet: you build it from source.
- Licensed under either of [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at your option. The four files ported from Flect (Convert / Compress) stay under Apache-2.0 with their notice ([THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)). The repository itself is still private.
- The name (Marktr) is provisional.
