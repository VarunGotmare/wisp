# Kit launcher design · liquid glass

- `liquid-glass.md`: the design language, how each trait maps to Windows / Tauri, and the open window-corner decision. Read this first.
- `tokens.css`: the source of truth for colour, type, radius, spacing, shadow, blur and motion. Switches on `<html>`: `data-theme="dark|light"`, `data-glass="on|off"`, `data-corners="liquid|native"`, `data-accent="mint|blue|graphite"` (mint is the default). **Kit follows the Windows app theme:** the app sets `data-theme` from `getCurrentWindow().theme()` / `prefers-color-scheme` and updates it live.
- `mockup.html`: nine states (collapsed bar, open with suggestions and chips, typing, scope token, no matches, calculator, action panel, clipboard history, key-cap footer). Tabs switch theme, corners, accent, wallpaper and glass. Its `<style>` starts with a verbatim copy of `tokens.css`, so edit `tokens.css` first and copy the change across.
- `pxl-language.md`: superseded. Kept for the pixel icon rules.

This is the design only. `src/styles/` still has the previous look. Token names the app uses are unchanged, so the new `tokens.css` resolves there, but `app.css` needs the component changes below.

## Layout

| Part | Size and shape |
|---|---|
| Launcher | 750 wide. Collapsed: capsule (radius 28). Expanded: radius 22. Rim, soft inner lip, 1px edge |
| Search bar | 56 high, 20 left padding, 16px pixel search icon in a 26px slot, query in Inter 20px, 2×24 accent caret |
| Result row | 40 high, inset 8 from the card edge, radius 14; 26px icon tile (radius 7) with a 16px pixel icon |
| Chip row | 40 high; chips are 26 high capsules with a 6px category dot |
| Scope token | 28 high capsule with a raised fill |
| Group label | 28 high, 11px semibold sentence case, pill count badge, optional right-side link |
| Row status | 11px, muted; accent dot only for live states; `✓` `+` `↗` otherwise |
| Empty state | body 288; hairline rings behind a 44px rounded tile; capsule `Clear search` button |
| Calculator | 128 high block, inset 8, radius 14 |
| Footer | **36 high** (was 34); status left, up to 5 key-cap hints right |
| Key cap | 18 high, radius 6, soft fill, mono 10px |
| Action panel | 300 wide, radius 16, padding 6, items 30 high radius 10; 8 from the right, 6 above the footer; blur 16 plus edge lens |
| Split view | list 42% / preview 58%, body 400; preview pane radius 14 |

- At most 8 rows, then scroll.
- Window: frameless, transparent, exactly the card while acrylic is on. The blur is native acrylic, not CSS.
- Set `data-glass="off"` when Windows "Transparency effects" is off or battery saver is on (the app already detects both).
- Set `data-corners="native"` while the window uses Windows' 8px rounding (option A in `liquid-glass.md`).

## Colour rules

- One accent, state only: caret, live dot, on chip (soft tint), focus ring, matched-letter underline, the open panel's key caps, toast tick. Nothing glows.
- Category colours appear only on pixel icons, 6–7px dots and swatches.
- Selection is a brighter lozenge (`--kit-glass-selected` + `--kit-glass-selected-rim`). No edge bar.
- The inverted capsule means "inside a view" (breadcrumb). A raised capsule means "filtering" (scope token).

## Keyboard

| Key | Root | Action panel open | Command view (e.g. Clipboard) |
|---|---|---|---|
| `Alt+Space` (global, configurable) | Toggle the launcher | | |
| `↑` `↓` (also `Ctrl+N` / `Ctrl+P`) | Move selection, wraps | Move in panel | Move in list |
| `Enter` | Run primary action | Run selected action | Primary (Paste) |
| `Ctrl+Enter` | Secondary action | | Copy without pasting |
| `Ctrl+K` | Open action panel | Close panel | Open action panel |
| `Alt+1`…`Alt+9` | Run that row directly | | |
| `Tab` / `Shift+Tab` | Autocomplete into a command if the selected row takes arguments; otherwise next / previous scope chip. In the empty state, widen to All | | Next filter chip |
| `/` at the start of the query | Open the scope list; `/files ` sets a scope token | | |
| `Esc` | Clear query; if empty, hide | Close panel only | Back to root |
| `Backspace` on empty query | Remove the scope token | | Back to root |
| `PageUp` `PageDown` / `Home` `End` | Jump through the list | | |

- Losing focus hides the launcher. Re-opening restores the last query, selected all.
- Selection moves are instant. The panel springs from the footer hint over `--kit-dur-slow`; the card materialises on open. No label scramble. All motion is off under `prefers-reduced-motion`.
- Group headers are not selectable.

## Mapping to React

Build on **cmdk** (list, grouping, keyboard) and **Radix UI** Popover (action panel), styled with the tokens.

| Component | Mockup class | Notes |
|---|---|---|
| `<LauncherShell>` | `.launcher` | The glass card; rim is a masked `::before`. Owns `data-theme`, `data-glass`, `data-corners`; resizes the window to content. |
| `<SearchBar>` | `.search` | Leading `<PixelIcon name="search">` (replaces `<BrandMark>`), input, optional `<Breadcrumb>` and trailing slot. |
| Caret | `.caret` | Just the native caret with `caret-color: var(--kit-accent)`; the old `<BlockCaret>` can go. |
| `<FilterChips>` | `.chips`, `.chip` | Roving focus; `on` chip sets the scope. Hidden at root once the query is non-empty. |
| `<ScopeToken>` | `.scope` | Before the input; removed by Backspace at caret 0. |
| `<ResultGroup>` | `.group-label`, `.badge` | Count without zero padding; plain text, `<Scramble>` removed. |
| `<ResultRow>` | `.row` | Props: `icon`, `title`, `subtitle`, `category`, `matches` (`<mark>`), `typeCode` (shown as a word; file extensions stay caps), `quickKey`, `status?: {label, kind: "live" \| "done" \| "add" \| "ext" \| "plain"}`. |
| `<PixelIcon>` | `.well.px` | Unchanged 8×8 bitmaps, `shape-rendering: crispEdges`, no glow. Installed apps show their real icon. |
| `<EmptyState>` | `.empty`, `.rings` | Six SVG circles; icon tile, copy, capsule button. |
| `<CalculatorResult>` | `.calc` | Count-up; sparks removed. |
| `<ActionPanel>` | `.action-panel` | Radix Popover. The lens needs the `#kit-lens` SVG filter and a displacement map sized to the panel: see `lens()` in the mockup script. |
| `<SplitView>` | `.split` | List + preview pane (ligatures off) + metadata. |
| `<Footer>` | `.footer` | `status` left, `hints: {label, keys[]}[]` right, key first. First hint is primary. |
| `<Toast>` | `.toast` | Capsule in the footer status slot. |
| `<Kbd>` | `kbd` | One rounded key cap; `<Keys>` renders a combo. |

Every result source returns the same `ResultItem` shape with a `category`, `typeCode` and `actions`. The first action is Enter, the second Ctrl+Enter, the rest live in the panel.

## Fonts and licences

| Font | Weights | Licence | How to ship |
|---|---|---|---|
| Inter (new, replaces Inter Tight) | 400, 500, 600, 700 | SIL OFL 1.1 | `@fontsource/inter`, bundled |
| JetBrains Mono (keys and code only) | 400, 500 | SIL OFL 1.1 | `@fontsource/jetbrains-mono`, bundled |

Keep the OFL text with the font files. Fallbacks are Segoe UI Variable and Cascadia Mono. Apple's SF fonts and assets are not used. Pixel icons are original 8×8 drawings made for Kit.
