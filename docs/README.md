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
3. **Files are the truth.** What you make is Markdown and JSON in the folder you opened, readable without the app. The app does not talk to the network unless you press something (today, the only thing that does is the browser showing a page you opened).

Not built: the app driving a web page to post for you, automatic replies or direct messages, automated operation of an account, paid APIs built in. Today the app does not send posts at all: you copy the text and post it yourself. The rules themselves are in [CLAUDE.md](../CLAUDE.md), under 「禁止事項」.

## Status

- Beta. Checked on Windows only.
- There is no installer yet: you build it from source.
- Licensed under either of [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at your option. The repository itself is still private.
- The name (Marktr) is provisional.
