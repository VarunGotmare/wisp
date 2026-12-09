# Liquid glass: Wisp's design language

Replaces `pxl-language.md` (owner feedback: rounded corners, less glow, take after Apple's Liquid Glass; keep the pixel icons).

## In one line

A rounded sheet of glass that lets the desktop through, lit by a thin bright rim, with concentric shapes inside it, one calm accent, and Wisp's 8×8 pixel icons as the only sharp-edged thing.

## What Liquid Glass is

Apple's material from WWDC 2025 (iOS / macOS 26). The traits that matter here:

- **Lensing.** The material bends light at its edges rather than only scattering it.
- **Specular highlights.** Light catches the rim and responds to shape and movement.
- **Adaptive.** Tint, shadow and contrast shift with what is behind, to keep text legible.
- **A layer above content.** Glass is for the floating controls, not for content. No glass on glass; things on glass use fills.
- **Concentric shapes.** Child radius = parent radius − padding. Capsules for controls.
- **Restrained colour.** Tint only the primary thing.
- **Morphing motion.** Menus grow out of their trigger; surfaces change shape rather than fade.
- **Accessibility.** Reduced transparency, increased contrast and reduced motion each change the material.

Sources:

- [Meet Liquid Glass, WWDC25 219](https://developer.apple.com/videos/play/wwdc2025/219/)
- [Get to know the new design system, WWDC25 356](https://developer.apple.com/videos/play/wwdc2025/356/)
- [Liquid Glass in the browser with CSS and SVG (kube.io)](https://kube.io/blog/liquid-glass-css-svg/)
- [Liquid glass effects with CSS and SVG (LogRocket)](https://blog.logrocket.com/how-create-liquid-glass-effects-css-and-svg/)
- [Tauri 2 window effects](https://v2.tauri.app/reference/javascript/api/namespacewindow/#effect)

## How each trait maps to Wisp on Windows

| Trait | In Wisp | Fidelity in the app | Cost |
|---|---|---|---|
| Blur of what's behind | Native acrylic (`set_effects`, already in `win/appearance.rs`) plus our tint on top | Real blur of the desktop, but Windows picks the blur radius, noise and base tint. CSS `backdrop-filter` **cannot** see the desktop, so `--wisp-glass-blur` and `--wisp-glass-saturate` only shape the mockup | Low at rest. Tauri warns acrylic is slow while resizing or dragging on some builds; the card resizes on every keystroke, so test it |
| Lensing, card edge | Not possible: the desktop is outside the webview | Faked with `--wisp-glass-highlight` (soft lit lip) and the rim | None |
| Lensing, floating panel | SVG `feImage` + `feDisplacementMap` used as `backdrop-filter: url(#wisp-lens)` | Real: the content behind the panel is inside the webview. Chromium only, which WebView2 is | Build the map once per panel size. Only on the action panel, never on the list |
| Specular rim | A 1px gradient ring drawn with a masked `::before` (`--wisp-glass-rim`) | Exact. Does not follow the pointer | None |
| Depth | Two levels: card, then action panel. Selected row, chips and keys are fills, not blurs | Exact | Low |
| Concentric corners | `--wisp-radius-card` 22 → rows 14; popover 16 → items 10; chips, token, buttons are capsules | Exact inside the card; the **window** corner is limited, see below | None |
| Continuous ("squircle") corners | Plain `border-radius`. CSS `corner-shape: squircle` can be added where WebView2 supports it | Approximate | None |
| Adaptive tint | Dark / light from the Windows theme; surfaces dense enough for muted text on a busy desktop | Does not adapt to what is actually behind: the webview can't sample it | None |
| Restrained colour | One accent (mint by default): caret, live dot, on chip, focus ring, matched-letter underline, open panel's keys | Exact | None |
| Morphing | Bar capsule eases into the card; panel springs from the `Ctrl K` hint | Panel: exact. Card growth: the native window must resize in step with the CSS, so keep the radius change short and test for a flash of acrylic | Medium |
| Reduced transparency / battery saver | `data-glass="off"`: solid surfaces, no blur, lens, sheen or noise | Exact | None |
| Increased contrast, reduced motion | `prefers-contrast: more` and `prefers-reduced-motion` blocks in `tokens.css` | Exact | None |
| Mica | Not used: it tints from the wallpaper only and doesn't show what is behind, wrong for a pop-up launcher | | |

## The window corner

Acrylic is painted by Windows over the whole window rectangle, and the window is exactly the card. Windows 11 rounds a window at about 8px (or 4px), not 22. A 22px CSS card on top of native acrylic would show acrylic spilling past its corners.

| Option | Corners | Real blur | Work | Risk |
|---|---|---|---|---|
| **A. Native** (`data-corners="native"`) | 8px | Yes | Small: set `DWMWCP_ROUND` instead of `DWMWCP_DONOTROUND`, turn on the window shadow | Low |
| **B. Own rounded backdrop** | 22px | Yes | Native code: a composition backdrop clipped to a rounded rect behind the webview | Unproven; needs a spike first |
| **C. No acrylic** (`data-corners="liquid"` + a surface around .92) | 22px | No, a near-solid frosted look | Small: drop `set_effects`, pad the window so the CSS shadow shows | Low; the desktop barely reads through |

**Decided: B is shipped** (`src-tauri/src/win/backdrop.rs`: a host-backdrop composition visual behind the webview with an anti-aliased rounded clip), with A as the automatic fallback if it can't be created.

Original suggestion: ship A, then try B as a spike. Everything inside the card (capsules, rim, concentric rows, panel lens) is the same in all three.

## Do

- Derive child radii from the parent. Never type a radius that isn't a token.
- Put glass on the shell and the one floating panel. Everything on them is a fill.
- Use the accent for state only. No coloured buttons, no glow, no coloured text in lists.
- Keep the pixel icons exactly as drawn, crisp, in their category colour.
- Sentence case. Mono only for key caps and code.

## Don't

- No neon halos, drop-shadowed icons, pulsing marks, sparks or scrambling text.
- No blur on rows, chips or keys.
- No lens on anything that scrolls or resizes continuously.
- Don't thin the surface to show more desktop; readability wins.
