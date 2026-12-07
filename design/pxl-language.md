# pxl design language

Taken from https://brainy.pxlvzn.in/ ("Second Brain"), fetched 2026-12-07. The site is static HTML. Its CSS (`base.css`, `style.css`, `views.css`, inline styles in `search.html` and `me.html`) and scripts (`app.js`) were readable without running JS, so every value below is copied, not guessed. The graph itself is drawn on a `<canvas>` by JS, so its look is described from the code, not from a render. Values the site doesn't have, and that Kit adds, are marked **[kit]**.

## In one line

A near-black terminal HUD: square hairline boxes, monospace caps with wide tracking, one glowing neon green, small glowing colour squares for categories, and text that decodes from random glyphs.

## Tokens

| Token | Value | Where on the site |
|---|---|---|
| Background | `#050505` | `base.css` `--bg`, `theme-color`, favicon |
| Foreground | `#f2f2f2` | `--fg` |
| Dim text | `rgba(242,242,242,.5)` | `--dim` |
| Faint text | `rgba(242,242,242,.3)` | `.dock-n`, `.build`, placeholders |
| Line (every border) | `rgba(242,242,242,.1)` | `--line` |
| Faint line (key caps) | `rgba(242,242,242,.14)` | `--faint` |
| Hover / focus border | `rgba(242,242,242,.4)` | `.search:focus-within`, all button hovers |
| Glass | `rgba(10,10,10,.72)` + `blur(10px)` | `--glass`, `.search`, `.vnav` |
| Card | `linear-gradient(180deg, rgba(14,14,14,.97), rgba(6,6,6,.99))` | `.pal` (the site's Ctrl+K palette) |
| Menu | `linear-gradient(180deg, rgba(16,16,16,.96), rgba(7,7,7,.98))`, border `.14`, `blur(14px)` | `.ctx` right-click menu |
| Selected row | `rgba(255,255,255,.06)` | `.results li.active`, `.pal li.on` |
| Accent | `#39ff6a` | `--accent`, brand mark, favicon square |
| Accent glow | `box-shadow: 0 0 12–14px #39ff6a` | `.brand-mark`, `.panel::before` |
| Selection | `rgba(57,255,106,.28)` | `::selection` |
| Danger | `#ff5f6d` / `#ff6b78` | `.m-err`, `.ctx button.danger` |
| Warning | `#ffb44d` | `search.html #state.off` |
| Categories | `#39ff6a #ff4fd8 #4d6bff #ff6a1a #ffe14d #22e4ff #ff3b5c #c4ff3b #a77bff #ffa94d #a0a4ab #ffffff` | `app.js` `PALETTE` (topic colours) |
| Mono | JetBrains Mono 300/400/500 | Google Fonts link, `--mono` |
| Sans | Inter Tight 300–600 | Google Fonts link, `--sans` |
| Radius | `0` everywhere (inputs set `border-radius: 0` on purpose) | `.editor input`, scrollbar thumb, range thumb |
| Ease | `cubic-bezier(0.16, 1, 0.3, 1)` | `--ease`, used for almost every transition |
| Grain | SVG `feTurbulence` noise, opacity `.06`, jittered with `steps(6)` | `.grain` |
| Vignette | `radial-gradient(ellipse at 50% 45%, transparent 45%, rgba(0,0,0,.75))` | `.vignette` |
| Scramble glyphs | `!<>-_\/[]{}=+*^?#01ABCDEFXYZ`, 420ms (labels) / 700ms (headings) | `app.js` `GLYPHS`, `scrambled()`, `scrambleEl()` |

## Type scale (from the site)

| Use | Style | Site rule |
|---|---|---|
| UI labels, tabs, dock heads | mono 9.5–10px, caps, tracking `.2em`, dim | `.dock-h`, `.vnav a`, `.md h2` |
| Buttons, hints | mono 10px, caps, tracking `.14em` | `.controls button`, `.panel-close` |
| Counts, codes, coords | mono 9.5–11px, tracking `.08em`, tabular figures | `.coords`, `.dock-n`, `.legend li` |
| Brand | mono 500 12px, tracking `.22em` | `.brand-name` |
| Menu rows | mono 11.5px | `.ctx button` |
| Content titles | Inter Tight 14–15px | `.pal li .t`, `.pk-t` |
| Body | Inter Tight 13–14.5px, line-height 1.55–1.65 | `.results li`, `.md` |
| Big numbers | mono 300 20px (stats) / Inter Tight 500 34px (tiles) | `.stat-v`, `me.html .tile b` |
| Headings | Inter Tight 500, tracking `-.015em` to `-.02em` | `.p-title`, `me.html h1` |

Spacing on the site isn't on a grid: buttons pad `7px 10px`, rows `8–9px 12–16px`, inputs `9px 12px` / `15px 16px`. Kit rounds these to a 4px grid **[kit]**.

## Do

- **Square everything.** 1px `--line` borders, no radius, no soft UI. Hover lifts the border to `.4` alpha, never adds a fill colour.
- **Mono caps for chrome, sans for content.** Anything that labels, counts or controls is JetBrains Mono, uppercase, widely tracked. Names, titles and prose are Inter Tight in sentence case.
- **One green, used sparingly and glowing.** Green marks "this is live / on / focused": the pulsing brand square, the `●` before an active toggle (`.controls button.on::before`), the `›` on a hovered menu item, the `//` before a section head, the 1px edge of the open panel, the toast's left border, matched search letters (`mark { color: var(--accent) }`).
- **Categories as small glowing squares.** 7–8px squares with `box-shadow: 0 0 10px currentColor` (`.sq`, `.legend li .sq`). Colour never fills a large area or colours body text.
- **Invert for the active tab.** The active view tab is `--fg` background with `--bg` text (`.vnav a.on`, `search.html .chip.on`).
- **Text-glyph icons.** The site has no icon font: it uses CSS triangles (`.caret`), `●`, `›`, `↗`, `✕`, `//`, `/` in a key cap. Kit adds 8×8 pixel glyphs for result rows, drawn on a hard pixel grid **[kit]**.
- **Short codes.** Item types are four-letter mono codes: `LNK NOTE IDEA BKMK QUOT VID TOOL BOOK` (`app.js TYPE_CODE`). Counts are zero-padded (`000`).
- **Motion with one curve.** `--ease` for slides and fades; 0.16s for menus (`ctx-in`: scale .96 → 1), 0.2s for colour, 0.35s for toasts, 0.7–0.9s for big panels. Text decodes from random glyphs; counters tick up. Grain jitters in `steps(6)`. All of it switches off under `prefers-reduced-motion`.
- **Plain, lowercase hints.** Placeholders and hints are lowercase and short: "search notes, tags, topics", "click hide · double-click solo". Middle dot ` · ` separates hints. Buttons are caps: "SHOW ALL", "ESC ✕". British spelling (customise, colour, initialising).
- **Keyboard first.** Every control has a single-key shortcut in its title ("Cluster by topic (G)"); key caps are 1px boxes with no fill (`.help-grid kbd`, `.ctx kbd`).

## Don't

- No rounded corners, pills, or soft drop shadows on small elements. The only round mark is a 1px ring (`.sq.ring`).
- No second accent. Blue, pink etc. are category colours only, never for focus or buttons.
- No filled coloured buttons. The one filled state is the inverted white tab (and, in Kit, the green key cap of an open panel's shortcut).
- No icon library glyphs with soft strokes; no emoji.
- No gradients for decoration. Gradients on the site are only near-black panel shading and the vignette.
- No light theme on the site. Kit's light variant is **derived** (inverted neutrals, darker green, no glow) and is opt-in.
- No custom cursors: the site keeps system cursors (`grab`, `grabbing`, `pointer`).

## Kit additions [kit]

- **Block caret**: a 10×22 green cell that blinks with `steps(1)`, in place of the thin system caret.
- **Pixel glyphs**: 8×8 one-colour bitmaps at 2px per pixel inside a 24px bordered well, tinted with the category colour and a faint glow. Installed apps show their real icon instead.
- **Pixel sparks** on the calculator answer: 4px squares in hard steps, green and the calc colour.
- **Grain inside the card** at 70% of the page grain, blended with `overlay`.
- **Light variant**: see `tokens.css`. Needs the owner's sign-off.
