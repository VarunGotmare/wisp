# Kit launcher design

- `tokens.css`: the source of truth for every colour, type, radius, spacing, shadow, blur and motion value. Dark is the default. Set `data-theme="light"` on `<html>` to force light; with no attribute it follows the OS.
- `mockup.html`: a static, self-contained mockup of six states (idle, grouped results, calculator, action panel, clipboard history, footer). Open it in a browser and use the Dark/Light toggle. Its tokens are a copy of `tokens.css`, so edit `tokens.css` first and copy the change across.

## Layout

| Part | Size |
|---|---|
| Launcher card | 750 wide, radius 16, 1px border, blur 40 + saturate 160% |
| Search bar | 60 high, 20 left padding, 20px glyph, 22px query text |
| Result row | 44 high, 12 side padding, radius 8, icon tile 28 (radius 6, 16px glyph) |
| Group label | 28 high, mono caps 10.5px, 6px category dot |
| List padding | 8 all round; show at most 8 rows, then scroll |
| Footer | 38 high; status on the left, up to 4 key hints on the right |
| Action panel | 300 wide, rows 34, radius 12, anchored 10px from the right and 8px above the footer |
| Split view | list 42% / preview 58%, body 400 high |
| Key cap | 20 high, min 20 wide, radius 4, mono 11px |

- The window is frameless and transparent. Size the Tauri window to the card plus about 32px on each side so the shadow isn't clipped. Place it about 22% down the active monitor, centred horizontally.
- The card grows downward only; the search bar never moves. Idle state is the bar alone, with no list or footer.
- Turn blur off and use `--kit-bg-card-solid` when Windows "Transparency effects" is off, or on battery saver.

## Colour rules

- One accent (`--kit-accent`, blue) for focus: caret, selected-row bar, match underline, active key hint, selected action.
- Category colours (`--kit-cat-*`) appear only on icon tiles, group dots and swatches. Never use them for text or backgrounds bigger than a tile.
- Selection is a neutral fill (`--kit-bg-selected`) plus the 3px accent bar, not a blue block.

## Keyboard

| Key | Root | Action panel open | Command view (e.g. Clipboard) |
|---|---|---|---|
| `Alt+Space` (global, configurable) | Toggle the launcher | | |
| `↑` `↓` (also `Ctrl+N` / `Ctrl+P`) | Move selection, wraps | Move in panel | Move in list |
| `Enter` | Run primary action | Run selected action | Primary (Paste) |
| `Ctrl+Enter` | Secondary action | | Copy without pasting |
| `Ctrl+K` | Open action panel | Close panel | Open action panel |
| `Alt+1`…`Alt+9` | Run that row directly | | |
| `Tab` | Autocomplete into a command | | |
| `Esc` | Clear query; if empty, hide | Close panel only | Back to root |
| `Backspace` on empty query | | | Back to root |
| `PageUp` `PageDown` / `Home` `End` | Jump through the list | | |

- Losing focus hides the launcher. Re-opening restores the last query, selected all, so typing replaces it.
- Selection moves are instant (no slide). Panels use `--kit-dur-base` with the spring curve. Respect `prefers-reduced-motion`.
- Group headers are not selectable; arrow keys skip them.

## Mapping to React

Import `tokens.css` once at the app root. Build these on a headless, accessible base rather than hand-rolled divs: **cmdk** for the list (filtering, grouping, keyboard nav, `aria-activedescendant`) and **Radix UI** (Popover for the action panel, plus its primitives elsewhere). Style them with the tokens, through Tailwind theme values that point at the CSS variables or through CSS modules.

| Component | Mockup class | Notes |
|---|---|---|
| `<LauncherShell>` | `.launcher` | The card. Owns theme, blur fallback, window resize to content height. |
| `<SearchBar>` | `.search` | Input, leading glyph, optional `<Breadcrumb>` and trailing slot (filter `<Select>`). |
| `<ResultList>` | `.list` | `Command.List`; renders groups from a provider registry. |
| `<ResultGroup>` | `.group-label` | `Command.Group` with `category` prop → dot colour. |
| `<ResultRow>` | `.row` | `Command.Item`; props: `icon`, `title`, `subtitle`, `category`, `matches` (ranges to underline), `accessory`. |
| `<IconTile>` | `.tile` | `category` sets `--c`; accepts an SVG or real app icon. |
| `<CalculatorResult>` | `.calc` | Shown above the list when the query parses as maths. Owns the spark effect. |
| `<ActionPanel>` | `.action-panel` | Radix Popover anchored to the footer hint; contains its own small cmdk list. |
| `<SplitView>` | `.split` | List + `<PreviewPane>` + `<MetadataList>` for clipboard, files, etc. |
| `<Footer>` | `.footer` | `status` slot on the left, `hints: {label, keys[]}[]` on the right. First hint is primary. |
| `<Kbd>` | `kbd` | Single key cap; `<Keys>` renders a combo. |

Every result source (apps, files, commands, clipboard) should return the same `ResultItem` shape with a `category` and a list of `actions`. The first action is the Enter action, the second is Ctrl+Enter, and the rest appear only in the action panel.
