# Lane `open-where`: the left rail goes to what is open, can be told where to put a view, and the window never fills with tabs

Read `.lane/rules.md` first. This lane may change `crates/app` only. No new crate, no network, no change to the saved layout's format beyond what part 3 names.

## Why

The owner, on 2026-12-05: "左のサイドバーをクリックしたら出てくるのはありがたいが、なんか使いづらい。クリックしてどこに置くかの選択を出せればいいかも。それか drag and drop で置けるようになること。普通に click した状態だと、もう開いてるタブに飛ぶようにしてほしい。あと Tab が多すぎると訳が分からんから、タブを開きすぎないようにロジックを組んだほうがいい。"

Today a view button on the left rail always opens one more of that view, wherever the app's rule puts it, even when the same view is already on screen; the user cannot say where it should go; and nothing stops the window from filling with panes and tabs until nothing reads well. The rail should be a way to get to things, not a way to make more of them.

Read first: `docs/map/design.md` (states, messages, the empty tab, the checklist in section 11), "型 A", "型 B" and "型 G" (drag) in `docs/map/build.md`, `crates/app/src/shell/nav_rail.rs` and `crates/app/src/nav.rs`, `Shell::open` in `crates/app/src/shell/mod.rs`, all of `crates/app/src/panes.rs` (`open`, `open_in`, `place`, `new_tab`, `plan`, `comfortable_width`, `MAX_PANES`, the Arrange code), `crates/app/src/tabs.rs` (`MAX_TABS` for Browser tabs), `crates/app/src/shell/tiles.rs` (how a pane is drawn, its tab strip, dragging a tab onto a pane and the drop areas that exist today), `crates/app/src/shell/new_tab.rs` (the empty tab's chooser), and `crates/app/src/commands.rs`.

## What to build

### 1. A click goes to what is open

- Clicking a view button on the rail (and the `Ctrl+1`…`Ctrl+9` keys, and the palette's Open commands): if a pane of that view is open in the current section, focus it (bring its tab to the front if it is a tab in a strip, and mark it the way a focused pane is marked); a second click on the same button while that pane is focused does nothing new. If several panes of that kind are open, go to the one used most recently. Only if none is open, open one as today.
- A view that is open in another section only: switch to that section and focus it; the status bar says where it went (`Calendar is in Contents`). If that is not what people expect for some kinds, say which and why in the report.
- The rail button of a view that is open in this section shows a small quiet dot (the "on" state of `design.md`); the focused one is "here now".

### 2. Telling it where

- **Drag a rail button onto a pane.** While dragging, the pane under the pointer shows five drop areas, as editors do: left, right, top, bottom (a new pane on that side, splitting this one) and the middle (replace this pane's view; if this pane holds a view with unsaved state, ask first). Reuse the drop areas that dragging a tab onto a pane already shows, if they exist; make both drags look and behave the same.
- **Hold `Alt` and click** (or right-click) a rail button: a small menu `Open Here`, `Open to the Right`, `Open Below`, `Open in New Tab` (the empty-tab placement), and `Go to Open One` when one is open. The same choices exist as commands in the palette, acting on the focused pane.
- A new pane that would fall under the minimum size is not made: the drop area shows as unavailable while dragging, and the menu item is greyed with the reason.

### 3. Not too many

- **One of each where one is enough.** Views that make no sense twice in a section (Content Calendar, Analytics, Clips, Asset Library, Guide, Convert / Compress) are never opened a second time in the same section: every way of opening one goes to the existing one. Views that are useful several times (Browser, Notes, Storyboard, Post Draft, Preview, SNS Columns, the empty tab) can be opened again with the explicit choices of part 2, but a plain click goes to the open one.
- **A soft limit on panes.** A section holds at most a number of panes the user can read at once: six by default (the hard cap `MAX_PANES` stays as it is). At the limit, a new view does not make another pane: it opens as a tab in the focused pane's strip (or replaces the empty tab if there is one), and the status bar says so once (`This section has 6 panes; Notes opened as a tab here.`). A setting `Panes per section` (4 to 8, "型 C") changes the limit; it is saved like other settings. If panes do not hold several views as tabs in this app, find out what the strip's tabs are, say so in the report, and make the limit refuse with the sentence instead.
- **Browser tabs.** Opening a page that is already open in a Browser tab of the same pane goes to that tab instead of opening a second one (same address after the app's own URL cleaning). The 20-tab cap stays; at 15 tabs the strip shows the count, quietly.
- Nothing is ever closed for the user: the limits only decide where new things go.

## Checking

- Tests, pure, in `panes.rs` or a new file beside it: "go to open" (none, one, several with the most recent, another section); the singletons; the soft limit with each placement; the drop areas' decisions for each side and for a pane too small; Browser dedup on cleaned addresses.
- On screen, at most six screenshots, `--fresh`, a scratch `--folder`, one app copy, no social section, no login: a click going to an open Calendar instead of opening a second; the dot on the rail; the Alt-click menu; a drag from the rail with the drop areas showing; the sentence at the soft limit; the light theme. Modifier keys cannot be posted: prove `Alt`+click by its command and by tests.
- Report (Japanese): what changed for the user and HOW to use it (click, Alt+click or right-click, drag, the setting), what nobody has seen, anything you decided beyond this brief.
