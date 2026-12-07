import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Footer } from "./components/Footer";
import { ResultList } from "./components/ResultList";
import { SearchBar } from "./components/SearchBar";
import { SettingsPanel } from "./components/SettingsPanel";
import { api, onLauncher } from "./lib/api";
import type { ResultItem } from "./lib/types";

type View = "search" | "settings";

export default function App() {
  const [view, setView] = useState<View>("search");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ResultItem[]>([]);
  const [selected, setSelected] = useState(0);
  /** Id of a result awaiting a confirming second Enter. */
  const [confirmingId, setConfirmingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const searchSeq = useRef(0);

  const runSearch = useCallback((q: string) => {
    // Drop responses that arrive after a newer query was sent.
    const seq = ++searchSeq.current;
    api.search(q).then(
      (items) => {
        if (seq !== searchSeq.current) return;
        setResults(items);
        setSelected(0);
      },
      (e) => setError(String(e)),
    );
  }, []);

  useEffect(() => {
    setConfirmingId(null);
    setError(null);
    runSearch(query);
  }, [query, runSearch]);

  // Backend events: window shown/hidden, tray "Settings…".
  useEffect(() => {
    const subs = [
      onLauncher("shown", () => {
        inputRef.current?.focus();
        inputRef.current?.select();
        runSearch(inputRef.current?.value ?? "");
      }),
      onLauncher("hidden", () => {
        setView("search");
        setQuery("");
        setConfirmingId(null);
        setError(null);
      }),
      onLauncher("open-settings", () => setView("settings")),
    ];
    return () => subs.forEach((p) => p.then((unlisten) => unlisten()));
  }, [runSearch]);

  // Size the transparent window to the content so nothing invisible sits on
  // top of other apps catching clicks.
  useLayoutEffect(() => {
    const el = shellRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      api.setHeight(el.getBoundingClientRect().height).catch(() => {});
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const run = useCallback(
    (index: number) => {
      const item = results[index];
      if (!item) return;
      setSelected(index);
      if (item.confirm && confirmingId !== item.id) {
        setConfirmingId(item.id);
        return;
      }
      setConfirmingId(null);
      api.runAction(item.id, item.action).catch((e) => setError(String(e)));
    },
    [results, confirmingId],
  );

  const onKeyDown = useCallback(
    (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (confirmingId) setConfirmingId(null);
        else if (view === "settings") setView("search");
        else api.hide();
        return;
      }
      if (view !== "search") return;

      const count = results.length;
      const move = (delta: number) => {
        e.preventDefault();
        setConfirmingId(null);
        if (count > 0) setSelected((s) => (s + delta + count) % count);
      };
      if (e.key === "ArrowDown") move(1);
      else if (e.key === "ArrowUp") move(-1);
      else if (e.key === "Enter") {
        e.preventDefault();
        run(selected);
      } else if (e.ctrlKey && /^Digit[1-9]$/.test(e.code)) {
        e.preventDefault();
        run(Number(e.code.slice(5)) - 1);
      }
    },
    [view, results.length, selected, confirmingId, run],
  );

  useEffect(() => {
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onKeyDown]);

  const selectedItem = results[selected];
  const confirm = selectedItem && confirmingId === selectedItem.id ? selectedItem.confirm : null;

  return (
    <div ref={shellRef} className="kit-shell">
      <div className="kit-panel">
        {view === "settings" ? (
          <SettingsPanel onClose={() => setView("search")} />
        ) : (
          <>
            <SearchBar ref={inputRef} value={query} onChange={setQuery} />
            <ResultList results={results} selected={selected} onSelect={setSelected} onRun={run} />
            {(results.length > 0 || error) && (
              <Footer selected={selectedItem} confirm={confirm} error={error} />
            )}
          </>
        )}
      </div>
    </div>
  );
}
