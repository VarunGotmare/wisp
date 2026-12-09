# Kit launch site

Plain static HTML, CSS and vanilla JS. No build step, no CDN, no tracking. Open `site/index.html`
in a browser, or serve the folder with any static host.

- `index.html`: the page (copy from `docs/site-copy.md`; Phosphor icons are an inline sprite at the top of `<body>`).
- `assets/tokens.css`: `design/tokens.css` with the light block wrapped in `prefers-color-scheme: light`.
- `assets/site.css`, `assets/site.js`: layout, glass, animated launcher, scroll-in, count-up. All motion is off under `prefers-reduced-motion`.
- `assets/img/*.webp`: screenshots from `docs/screenshots/` (1600 px and 800 px, `<picture>` swaps dark and light).
- `assets/fonts`: Inter and JetBrains Mono (variable, Latin), SIL OFL. Icons: Phosphor (MIT), see `assets/LICENSE-phosphor-icons.txt`.
- `assets/og.png`, `favicon.svg`, `favicon-32.png`, `apple-touch-icon.png`: built from the Kit mark.
- `screenshots/`: full-page captures (desktop dark, desktop light, mobile dark).

Before deploying: set absolute URLs for `og:image` and `twitter:image` (they are relative so the page works from disk),
and update the version and installer file name in the Download links when a new release ships.
