# site/

The website. A static page, no build step: open `index.html` in a browser.

The page is the app: a copy of the app's window, ported from `crates/app`, that starts flat and usable, leans back into 3D and comes apart into its layers, shows one part at a time with a caption tied to it, and comes together again.

- `tokens.css` is generated from `crates/app/src/ui.rs` (sizes and both themes' colours). After changing `ui.rs`, run `node site/tools/gen-tokens.mjs`.
- `app.css`, `app.js`, `icons.js`: the window (structure after `shell/*.rs`; icons are Lucide, as in the app; the site marks are the app's own files).
- `journey.css`, `journey.js`: the opening (the window assembles from its pieces), the camera, the board, the unfolding, the copy that stands beside the window, the captions. Tune `STAND` (where the copy stands), `SHOTS` (angle and lens per figure), `STAGGER` and `HINGE` (the unfolding) in `journey.js`.
- Trial effects (a trail behind what moves, lines of light and stripes where a copy lands, an ellipse on what is moving) are off; open `index.html?fx=1` to see them.
- `gallery.js`: the "made with the app" section, a strip of work that flows in from the right without end (it stops under the pointer and speeds up while the page scrolls). Four named pieces carry captions: put work in `site/assets/gallery/` as `post`, `research`, `script`, `storyboard` with `.mp4`, `.webp`, `.png` or `.jpg`; a missing one shows an empty frame. That folder is not in Git: for now it holds stand-ins from another company's site, only to look at the layout; `placeholder.js` in it lists further stand-ins (`GALLERY_EXTRA`) and makes every card say what it is. Replace them with real work before publishing.
- `i18n.js`: every word outside the window, Japanese and English. `brand.js`: the name (provisional) and the version shown in the status bar.
- `core.js`: the animation loop, the spring, language and theme.
- Check it without opening a browser window: `node tools/ui-check/site-shot.mjs site/index.html <out prefix> wait:1000 shot:flat` (headless Edge; prints page errors).

Nothing is fetched from the network. Narrow screens and reduced motion get the window scaled to fit and the figures as still plates.

## The bar, the landing and the way in

- `header.js`, `header.css`: the bar across the top (name, version, Docs, GitHub, language, theme, Install). It steps away while the page is scrolled down and comes back on the way up. Install opens a panel with what there is: the commands that build the app from source, what they need, and a link to Getting started. There is no installer, and the panel says so. The links, and whether the repository is private, are in `brand.js`.
- `landing.js`, `landing.css`, `points.js`: photographs of the app, worked on by the scroll. One card tilts flat (the scroll card), appears as a dot matrix (and is one again under the pointer), and is cut into a grid whose cells turn over to show the parts. Then a wall of all the photographs. Tune the steps at the top of `landing.js`. Turning one photograph into the next with particles is stopped for now (`SEQ` in `landing.js` holds one name; with more it comes back).
- `assets/shots/*.png` and `shots.js` are made by `tools/shots.ps1` from the running app (a sample folder from `tools/shots/make-ws.mjs`): `pwsh site/tools/shots.ps1 -Exe <copy of app.exe> -Work <temp folder>`. Take them again when the app's look changes, and set `brand.js` to the version photographed.
- The way into the walk-through (`journey.js`: `drawEntry`): a photograph of the app lies where the working copy lies, and a band of particles crosses it and leaves the copy behind. The particles are coloured from the photograph and from `copy-sample.js`, a small picture of the copy's first screen in each theme: `pwsh site/tools/copy-sample.ps1` makes it again (do so when the copy's first screen changes).
- The board behind the walk-through answers the pointer, quietly (`journey.js`: `turnSquares`): small squares of a fine grid turn over to a pale orange under the pointer, and a click sends a small ring out.
- What the owner has said so far (2026-12-04): turning photographs into each other as its own section, stop; the tear down the middle did not fit; particles are for moving on to the next section; the board was too loud, make the grid finer. The cut into parts, the wall and the bar have not been commented on yet.
