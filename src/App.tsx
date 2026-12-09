import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ActionPanel } from "./components/ActionPanel";
import { BrightnessView } from "./components/BrightnessView";
import { CalculatorResult } from "./components/CalculatorResult";
import { ColorView } from "./components/ColorView";
import { EmptyState } from "./components/EmptyState";
import { Footer, type Hint } from "./components/Footer";
import { ResultList, toSections } from "./components/ResultList";
import { enterLabel } from "./components/ResultRow";
import { SearchBar } from "./components/SearchBar";
import { SettingsPanel } from "./components/SettingsPanel";
import { ToolStrip } from "./components/ToolStrip";
import { api, onColorPicked, onLauncher } from "./lib/api";
import { looksLikeColor } from "./lib/color";
import { confirmStep, type Armed } from "./lib/confirm";
import { onFileDrop } from "./lib/drag";
import { describeIndex, useIndexStatus } from "./lib/indexStatus";
import { nextScope, parseScopeToken, scopeForKey, scopeRows } from "./lib/scopes";
import type { ColorInfo, ItemAction, Picked, ResultItem, Scope } from "./lib/types";

type View = "search" | "settings" | "brightness";

export default function App() {
  const [view, setView] = useState<View>("search");
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<Scope>("all");
  // Results are kept with the query they answer, so the empty state never
  // flashes while a newer search is still running.
  const [found, setFound] = useState<{ query: string; scope: Scope; items: ResultItem[] }>({
    query: "",
    scope: "all",
    items: [],
  });
  const [selected, setSelected] = useState(0);
  /** The result awaiting a confirming second Enter. */
  const [confirming, setConfirming] = useState<Armed | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Selected line of the Ctrl+K panel, or null when it is closed. */
  const [panel, setPanel] = useState<number | null>(null);
  /** The colour typed in the field, when it is one. */
  const [typed, setTyped] = useState<{ input: string; info: ColorInfo } | null>(null);
  /** The last pick, while the launcher stays open. */
  const [picked, setPicked] = useState<Picked | null>(null);
  /** A file is being dragged over the launcher. */
  const [dropping, setDropping] = useState(false);
  /** A dropped path whose actions open once its row arrives. */
  const dropped = useRef<string | null>(null);
  const index = useIndexStatus(view === "search" && scope === "files");

  const inputRef = useRef<HTMLInputElement>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const searchSeq = useRef(0);
  const latest = useRef({ query, scope });
  latest.current = { query, scope };

  const runSearch = useCallback((q: string, s: Scope) => {
    // Drop responses that arrive after a newer query was sent.
    const seq = ++searchSeq.current;
    const done = (items: ResultItem[]) => {
      if (seq !== searchSeq.current) return;
      setFound({ query: q, scope: s, items });
    };
    // The colour view lists nothing.
    if (s === "color") done([]);
    else if (s === "all" && q.startsWith("/")) done(scopeRows(q));
    else api.search(q, s).then(done, (e) => setError(String(e)));
  }, []);

  useEffect(() => {
    setConfirming(null);
    setError(null);
    setSelected(0);
    setPanel(null);
    runSearch(query, scope);
  }, [query, scope, runSearch]);

  const colorInput = scope === "color" || (scope === "all" && looksLikeColor(query)) ? query.trim() : "";
  useEffect(() => {
    let stale = false;
    if (!colorInput) setTyped(null);
    else
      api.colorInfo(colorInput).then(
        (info) => !stale && setTyped(info ? { input: colorInput, info } : null),
        (e) => setError(String(e)),
      );
    return () => {
      stale = true;
    };
  }, [colorInput]);
  const colorView = scope === "color" || (typed !== null && typed.input === colorInput && colorInput !== "");

  useEffect(() => {
    const subs = [
      onColorPicked((p) => {
        setView("search");
        setPanel(null);
        setQuery("");
        setScope("color");
        setPicked(p);
        inputRef.current?.focus();
      }),
      onFileDrop(setDropping, (path) => {
        dropped.current = path;
        setView("search");
        setScope("all");
        setQuery(path);
        api.focus().then(() => inputRef.current?.focus());
      }),
    ];
    return () => subs.forEach((p) => p.then((unlisten) => unlisten()));
  }, []);

  // New results as the index fills up.
  useEffect(() => {
    if (index?.indexing) runSearch(latest.current.query, latest.current.scope);
  }, [index, runSearch]);

  // Backend events: window shown/hidden, tray "Settings…".
  useEffect(() => {
    const subs = [
      onLauncher("shown", () => {
        inputRef.current?.focus();
        inputRef.current?.select();
        runSearch(latest.current.query, latest.current.scope);
      }),
      onLauncher("hidden", () => {
        setView("search");
        setQuery("");
        setScope("all");
        setConfirming(null);
        setError(null);
        setPanel(null);
        setPicked(null);
      }),
      onLauncher("open-settings", () => setView("settings")),
    ];
    return () => subs.forEach((p) => p.then((unlisten) => unlisten()));
  }, [runSearch]);

  // Size the window to the card: the native acrylic fills the whole window,
  // so anything outside the card would show as a square halo.
  useLayoutEffect(() => {
    const el = shellRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      api.setHeight(el.getBoundingClientRect().height).catch(() => {});
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const sections = useMemo(
    () => toSections(found.items, !found.query.trim() && found.scope === "all"),
    [found],
  );
  /** Rows in on-screen order; `selected` indexes into this. */
  const rows = useMemo(
    () => [...found.items.filter((r) => r.kind === "calc"), ...sections.flatMap((s) => s.items)],
    [found, sections],
  );

  // Offer what can be done with a dropped file straight away.
  useEffect(() => {
    const item = found.items[0];
    if (!dropped.current || found.query !== dropped.current || !item) return;
    dropped.current = null;
    setPanel(0);
  }, [found]);

  const changeScope = useCallback((s: Scope) => {
    setScope(s);
    inputRef.current?.focus();
  }, []);

  const changeQuery = useCallback(
    (text: string) => {
      const token = scope === "all" ? parseScopeToken(text) : null;
      if (token) {
        setScope(token[0]);
        setQuery(token[1]);
      } else {
        setQuery(text);
      }
    },
    [scope],
  );

  /** `repeat`: a held key or double-click, which must not confirm anything. */
  const run = useCallback(
    (index: number, repeat = false) => {
      const item = rows[index];
      // Rows that need confirming are judged below.
      if (!item || (repeat && !item.confirm)) return;
      setSelected(index);
      if (item.action.type === "scope") {
        setScope(item.action.scope);
        setQuery("");
        return;
      }
      if (item.action.type === "showBrightness") {
        setView("brightness");
        return;
      }
      if (item.action.type === "showColor") {
        setScope("color");
        setQuery(item.action.hex);
        return;
      }
      if (item.confirm) {
        const now = performance.now();
        const step = confirmStep(confirming, item.id, repeat, now);
        if (step === "arm") setConfirming({ id: item.id, at: now });
        if (step !== "run") return;
      }
      setConfirming(null);
      api.runAction(item.id, item.action).catch((e) => setError(String(e)));
    },
    [rows, confirming],
  );

  const selectedItem = rows[selected];
  /** Enter's action followed by the rest, for the panel and Ctrl+Enter. */
  const menu = useMemo<ItemAction[]>(
    () =>
      selectedItem?.actions.length
        ? [{ label: enterLabel(selectedItem), action: selectedItem.action }, ...selectedItem.actions]
        : [],
    [selectedItem],
  );

  const runMenu = useCallback(
    (i: number) => {
      const entry = menu[i];
      if (!entry || !selectedItem) return;
      setPanel(null);
      api.runAction(selectedItem.id, entry.action).catch((e) => setError(String(e)));
    },
    [menu, selectedItem],
  );

  const isEmpty =
    rows.length === 0 && query.trim() !== "" && found.query === query && found.scope === scope;

  const clear = useCallback(() => {
    setQuery("");
    inputRef.current?.focus();
  }, []);

  const onKeyDown = useCallback(
    (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (panel !== null) setPanel(null);
        else if (confirming) setConfirming(null);
        else if (view !== "search") setView("search");
        else if (query) setQuery("");
        else if (scope !== "all") setScope("all");
        else api.hide();
        return;
      }
      if (view !== "search") return;
      const tool = panel === null ? scopeForKey(e) : null;
      if (tool) {
        e.preventDefault();
        // A half-typed "/…" is only a way of choosing a scope.
        if (query.startsWith("/")) setQuery("");
        changeScope(tool);
        return;
      }
      // The colour view handles its own keys; these two stay launcher-wide.
      if (colorView && e.key !== "Tab" && e.key !== "Backspace") return;
      const key = e.key.toLowerCase();
      if (e.ctrlKey && key === "k") {
        e.preventDefault();
        setPanel(panel === null && menu.length ? 0 : null);
        return;
      }
      if (panel !== null) {
        const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (step) setPanel((panel + step + menu.length) % menu.length);
        else if (e.key === "Enter" && !e.repeat) runMenu(panel);
        // Anything else goes nowhere while the panel is open.
        e.preventDefault();
        return;
      }

      const count = rows.length;
      const move = (delta: number) => {
        e.preventDefault();
        setConfirming(null);
        if (count > 0) setSelected((s) => (s + delta + count) % count);
      };
      if (e.key === "ArrowDown" || (e.ctrlKey && key === "n")) move(1);
      else if (e.key === "ArrowUp" || (e.ctrlKey && key === "p")) move(-1);
      else if (e.key === "PageDown" || e.key === "PageUp") {
        e.preventDefault();
        const step = e.key === "PageDown" ? 7 : -7;
        setSelected((s) => Math.max(0, Math.min(count - 1, s + step)));
      } else if (e.key === "Tab") {
        e.preventDefault();
        // Autocomplete only when the selected command takes arguments;
        // otherwise Tab walks the tool strip.
        const completion = e.shiftKey ? undefined : rows[selected]?.completion;
        if (completion) changeQuery(completion);
        else if (isEmpty) setScope("all");
        else setScope(nextScope(scope, e.shiftKey ? -1 : 1));
      } else if (e.key === "Backspace" && scope !== "all" && !e.repeat) {
        const el = inputRef.current;
        if (el && el.selectionStart === 0 && el.selectionEnd === 0) {
          e.preventDefault();
          setScope("all");
        }
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (!e.ctrlKey) run(selected, e.repeat);
        else if (!e.repeat) runMenu(1);
      } else if (e.altKey && /^Digit[1-9]$/.test(e.code)) {
        e.preventDefault();
        run(Number(e.code.slice(5)) - 1, e.repeat);
      }
    },
    [view, query, scope, rows, selected, confirming, isEmpty, run, changeQuery, changeScope, panel, menu, runMenu, colorView],
  );

  useEffect(() => {
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onKeyDown]);

  const confirm = selectedItem && confirming?.id === selectedItem.id ? selectedItem.confirm : null;
  const calc = rows[0]?.kind === "calc" ? rows[0] : null;
  const showTools = !query || scope !== "all";
  const hasBody = rows.length > 0 || isEmpty || error !== null || scope === "files";
  const count = `${rows.length} result${rows.length === 1 ? "" : "s"}`;
  const status =
    scope === "files" && index ? (index.problem ?? describeIndex(index)) : count;

  const hints: Hint[] = [];
  if (selectedItem) hints.push({ keys: ["↵"], label: enterLabel(selectedItem) });
  hints.push({ keys: ["↑", "↓"], label: "Move" });
  hints.push({ keys: ["Tab"], label: selectedItem?.completion ? "Complete" : "Tools" });
  if (menu.length) hints.push({ keys: ["Ctrl", "K"], label: "Actions" });
  hints.push({ keys: ["Esc"], label: query || scope !== "all" ? "Clear" : "Close" });

  return (
    <div ref={shellRef}>
      <div className={`kit-card${panel !== null ? " has-panel" : ""}${dropping ? " is-dropping" : ""}`}>
        {view === "settings" ? (
          <SettingsPanel onClose={() => setView("search")} />
        ) : view === "brightness" ? (
          <BrightnessView onClose={() => setView("search")} />
        ) : (
          <>
            <SearchBar
              ref={inputRef}
              value={query}
              scope={scope}
              count={rows.length}
              onChange={changeQuery}
            />
            {showTools && <ToolStrip scope={scope} onChange={changeScope} />}
            {colorView && (
              <ColorView
                typed={typed?.info ?? null}
                invalid={colorInput !== "" && typed?.input !== colorInput}
                picked={picked}
                onTyped={() => {
                  setScope("color");
                  setQuery("");
                }}
              />
            )}
            {!colorView && calc && (
              <CalculatorResult
                item={calc}
                query={found.query}
                selected={selected === 0}
                onHover={() => setSelected(0)}
                onRun={() => run(0)}
              />
            )}
            {!colorView && (
            <ResultList
              sections={sections}
              selected={selected}
              query={found.query}
              onSelect={setSelected}
              onRun={run}
            />
            )}
            {!colorView && isEmpty && (
              <EmptyState
                query={query}
                scope={scope}
                note={scope === "files" && index?.indexing ? "Still indexing" : undefined}
                onClear={clear}
                onWiden={() => changeScope("all")}
              />
            )}
            {!colorView && hasBody && (
              <Footer
                status={status}
                hints={hints}
                activeLabel={panel !== null ? "Actions" : undefined}
                confirm={confirm}
                error={error}
              />
            )}
            {panel !== null && selectedItem && (
              <ActionPanel
                item={selectedItem}
                actions={menu}
                selected={panel}
                onHover={setPanel}
                onRun={runMenu}
              />
            )}
          </>
        )}
      </div>
    </div>
  );
}
