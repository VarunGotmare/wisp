# Kit launcher design · pxl glass

- `pxl-language.md`: the design language taken from brainy.pxlvzn.in, with every token traced to the site's CSS, plus the do / don't rules. Its **Glass layer** section covers Kit's addition ("pxl with a bit of glass") and the patterns taken from the owner's reference shots. Read this first.
- `tokens.css`: the source of truth for colour, type, radius, spacing, shadow, blur, texture and motion. Dark is the language and the default. `data-theme="light"` on `<html>` switches to a light variant that Kit derived (the site has no light mode). **Kit follows the Windows app theme:** on startup the app sets `data-theme` from `matchMedia("(prefers-color-scheme: light)")` (or Tauri `getCurrentWindow().theme()`) and updates it on the change event / `onThemeChanged`, so switching Windows between light and dark re-themes the launcher live. The mockup keeps manual DARK / LIGHT tabs for review only.
- `mockup.html`: a static, self-contained mockup of nine states (collapsed bar, open with suggestions and chips, typing, scope token, no matches, calculator, action panel, clipboard history, key-cap footer), each over a sample wallpaper so the glass reads. Tabs at the top switch THEME (dark / light), WALLPAPER (bloom / pixel / plain; mockup props only) and GLASS (on / off = the solid fallback). Its `<style>` starts with a verbatim copy of `tokens.css`, so edit `tokens.css` first and copy the change across.

## Layout

| Part | Size |
|---|---|
| Launcher card | 750 wide, radius 0, glass: `--kit-glass-surface` + top sheen, `blur(32px) saturate(1.15)`, 1px `--kit-glass-edge` border, 1px inner top highlight, grain as acrylic noise |
| Search bar | 56 high, 20 left padding, 9px pulsing green mark, query in JetBrains Mono 300 20px, 10×22 block caret |
| Result row | 40 high, 20 left / 16 right padding, 24px bordered icon well with a 16px pixel glyph |
| Chip row | 40 high, under the search bar; chips 24 high, square, 1px line, 6px category square |
| Scope token | 26 high, bordered (`--kit-line-hover`), category square + caps name, sits before the query |
| Group label | 28 high, `// LABEL` in mono 10px caps `.2em`, then a 15px square count badge; optional right-side link (`SHOW ALL`) |
| Row status label | right-aligned mono 9.5px caps; green `●` only for live states, muted `✓` `+` `↗` otherwise |
| Empty state | body 288 high; dithered pixel rings (4px grid, 3px dots) around a 44px glyph well; bordered `CLEAR SEARCH` button |
| List padding | 6 top and bottom, rows run edge to edge; at most 8 rows, then scroll |
| Footer | 34 high; status on the left, up to 5 key-cap hints on the right, key first then word |
| Action panel | 300 wide, padding 5, rows ~30 (mono 11.5px, padding 7/9), anchored 12px from the right and 8px above the footer; raised glass (`--kit-glass-surface-raised`, blur 20) |
| Split view | list 42% / preview 58%, body 400 high |
| Key cap | 18 high, min 18 wide, radius 0, 1px `--kit-line-faint` border, no fill, mono 9.5px |

- The window is frameless and transparent. Size the Tauri window to the card plus about 48px on each side so the 90px shadow isn't clipped. Place it about 22% down the active monitor, centred.
- The card grows downward only; the search bar never moves. Idle is the bar alone.
- Set `data-glass="off"` on `<html>` when Windows "Transparency effects" is off (registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\EnableTransparency` = 0), on battery saver, or if backdrop-filter is unsupported. The glass tokens then fall back to the solid card with no blur, sheen or grain. Listen for the change and update live, like the theme.
- The blur is CSS `backdrop-filter` inside a transparent Tauri window (`transparent: true`, no window effects needed), so it blurs the real desktop behind the window. If WebView2 can't see through on some machines, use Tauri's `windowEffects: ["acrylic"]` with a fully transparent body and keep only the tint and highlight in CSS. Test both on Windows 11 before choosing.

## Colour rules

- One accent, `--kit-accent` (#39ff6a), for anything live, on or focused: caret, brand mark, selected-row edge, matched letters, `//` before labels, `›` on the selected action, toast edge, open-panel key cap. It glows in dark and doesn't in light.
- Category colours (`--kit-cat-*`, from the site's topic palette) appear only on pixel glyphs, 7–8px squares and swatches. Never as text or as a large fill.
- Selection is the faint glass fill (`--kit-glass-selected`) plus a 1px green edge. The only filled block is an inverted chip (breadcrumb), as on the site's active tab. The on filter chip is the green soft fill with a green border, not a solid fill.
- The wallpaper is the only colour behind the UI. The launcher never draws coloured gradients of its own.

## Keyboard

| Key | Root | Action panel open | Command view (e.g. Clipboard) |
|---|---|---|---|
| `Alt+Space` (global, configurable) | Toggle the launcher | | |
| `↑` `↓` (also `Ctrl+N` / `Ctrl+P`) | Move selection, wraps | Move in panel | Move in list |
| `Enter` | Run primary action | Run selected action | Primary (Paste) |
| `Ctrl+Enter` | Secondary action | | Copy without pasting |
| `Ctrl+K` | Open action panel | Close panel | Open action panel |
| `Alt+1`…`Alt+9` | Run that row directly | | |
| `Tab` / `Shift+Tab` | Autocomplete into a command if the selected row takes arguments; otherwise next / previous scope chip. In the empty state, widen to ALL | | Next filter chip |
| `/` at the start of the query | Open the scope list; `/files ` sets a scope token | | |
| `Esc` | Clear query; if empty, hide | Close panel only | Back to root |
| `Backspace` on empty query | Remove the scope token | | Back to root |
| `PageUp` `PageDown` / `Home` `End` | Jump through the list | | |

- Losing focus hides the launcher. Re-opening restores the last query, selected all.
- Selection moves are instant. The action panel scales in over `--kit-dur-fast` (160ms) with `--kit-ease`. Group labels scramble in over `--kit-dur-scramble` (420ms) the first time a group appears, not on every keystroke. All motion is off under `prefers-reduced-motion`.
- Group headers are not selectable; arrow keys skip them.

## Mapping to React

Import `tokens.css` once at the app root. Build on a headless, accessible base rather than hand-rolled divs: **cmdk** for the list (filtering, grouping, keyboard nav, `aria-activedescendant`) and **Radix UI** (Popover for the action panel). Style with the tokens, through Tailwind theme values that point at the CSS variables or through CSS modules. Set `borderRadius` to `0` in the Tailwind theme so nothing rounds by accident.

| Component | Mockup class | Notes |
|---|---|---|
| `<LauncherShell>` | `.launcher` | The glass card. Owns `data-theme` and `data-glass` (from Windows settings), window resize to content height. |
| `<SearchBar>` | `.search` | `<BrandMark>`, input with `<BlockCaret>`, optional `<Breadcrumb>` and trailing slot (`<Select>`, result count). |
| `<BrandMark>` | `.brand-mark`, `.mark` | 9px (7px in footer) green square, pulsing. |
| `<BlockCaret>` | `.caret` | Draw over a transparent native caret (`caret-color: transparent`), positioned at the selection end. |
| `<ResultList>` | `.list` | `Command.List`; renders groups from a provider registry. |
| `<FilterChips>` | `.chips`, `.chip` | Roving focus; `on` chip sets the scope. Hidden at root once the query is non-empty. |
| `<ScopeToken>` | `.scope` | Rendered inside the search field before the input; removed by Backspace at caret 0. |
| `<ResultGroup>` | `.group-label`, `.badge` | `Command.Group`; heading uses `<Scramble>`; zero-padded count badge; optional trailing link. |
| `<EmptyState>` | `.empty`, `.rings` | Generates the dithered rings (see the mockup script), glyph well, copy, `CLEAR SEARCH` button. |
| `<ResultRow>` | `.row` | `Command.Item`; props: `icon`, `title`, `subtitle`, `category`, `matches` (ranges wrapped in `<mark>`), `typeCode`, `quickKey`, `status?: {label, kind: "live" \| "done" \| "add" \| "ext" \| "plain"}` (`.state-lbl`). |
| `<PixelIcon>` | `.well.px` | Takes an 8×8 bitmap (`string[8]`, `#` = on) and renders `<rect>`s with `shape-rendering: crispEdges`. Bitmaps are in the mockup's script (`G`). Falls back to the real app icon for installed apps. |
| `<Scramble>` | `[data-scramble]` | Decodes text from `--kit-scramble-glyphs` left to right. |
| `<CalculatorResult>` | `.calc` | Shown above the list when the query parses as maths; count-up and pixel sparks. |
| `<ActionPanel>` | `.action-panel` | Radix Popover anchored to the footer hint; its own small cmdk list; `›` on the selected item. |
| `<SplitView>` | `.split` | List + `<PreviewPane>` (ligatures off) + `<MetadataList>` (`.meta-table`). |
| `<Footer>` | `.footer` | `status` slot left, `hints: {label, keys[]}[]` right, rendered key first. First hint is primary. |
| `<Toast>` | `.toast` | Inline in the footer status slot, green left edge. |
| `<Kbd>` | `kbd` | One square key cap; `<Keys>` renders a combo. |

Every result source (apps, files, commands, clipboard) returns the same `ResultItem` shape with a `category`, a four-letter `typeCode` and a list of `actions`. The first action is Enter, the second is Ctrl+Enter, the rest live in the action panel.

## Fonts and licences

| Font | Weights used | Licence | How to ship |
|---|---|---|---|
| JetBrains Mono | 300, 400, 500 | SIL Open Font License 1.1 | `@fontsource/jetbrains-mono` (npm), bundled with the app; no network at runtime |
| Inter Tight | 400, 500 | SIL Open Font License 1.1 | `@fontsource/inter-tight` (npm), bundled |

Both are free to bundle and redistribute inside the app; keep the OFL text with the font files (Fontsource packages include it). The mockup loads the same packages from jsDelivr. Fallbacks are Cascadia Mono and Segoe UI Variable, which ship with Windows 11.

Pixel glyphs are original 8×8 drawings made for Kit; no icon set is used.
