# Marktr site (static, no build)

- Open `index.html` directly in a browser (`file://` works). The only network request is Google Fonts.
- The product name and tagline live in `brand.js` (one place; the name is provisional).
- All copy, Japanese (default) and English, lives in `i18n.js`; `{name}` is replaced with the brand name.
- Scripts load in order: `brand.js`, `i18n.js`, `main.js` (springs, theme, language, reveals), `demo.js`, `scene.js` (3D hero).
- Screenshots: `assets/app-light.png` and `assets/app-dark.png` (copied from `docs/screenshots/2026-11-29_theme-orange-*.png`).
- Phone slot: add `assets/phone-1.png` (portrait, about 9:19.5) and it replaces the "coming" placeholder.
- Film slot: add `assets/intro.mp4` (16:9) and a `<video controls>` replaces the placeholder.
- Motion tuning: spring presets in `main.js` (`SPRINGS`), scroll phases and angles at the top of `scene.js` (`PH`, `TILT_X`, ...).
