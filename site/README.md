# site/

The website. A static page, no build step: open `index.html` in a browser.

The page is the app: a copy of the app's window, ported from `crates/app`, that starts flat and usable, leans back into 3D and comes apart into its layers, shows one part at a time with a caption tied to it, and comes together again.

- `tokens.css` is generated from `crates/app/src/ui.rs` (sizes and both themes' colours). After changing `ui.rs`, run `node site/tools/gen-tokens.mjs`.
- `app.css`, `app.js`, `icons.js`: the window (structure after `shell/*.rs`; icons are Lucide, as in the app; the site marks are the app's own files).
- `journey.css`, `journey.js`: the camera, the board, the unfolding, the copies pulled out beside the window, the captions. Tune `DETAILS` (where each copy stands), `SHOTS` (angle and lens per figure), `STAGGER` and `HINGE` (the unfolding) in `journey.js`.
- Trial effects (a trail behind what moves, lines of light and stripes where a copy lands, an ellipse on what is moving) are on by default; open `index.html?fx=0` to see the page without them.
- `i18n.js`: every word outside the window, Japanese and English. `brand.js`: the name (provisional) and the version shown in the status bar.
- `core.js`: the animation loop, the spring, language and theme.
- Check it without opening a browser window: `node tools/ui-check/site-shot.mjs site/index.html <out prefix> wait:1000 shot:flat` (headless Edge; prints page errors).

Nothing is fetched from the network. Narrow screens and reduced motion get the window scaled to fit and the figures as still plates.
