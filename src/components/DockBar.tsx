// The search bar docked to file dialogs and Explorer windows (its own window,
// see src-tauri/src/dock). Type to find a file or folder and the window in
// front goes there; Esc gives the keyboard back to it.
import {
  ClockCounterClockwiseIcon,
  FileIcon,
  FolderIcon,
  MagnifyingGlassIcon,
  StarIcon,
  WrenchIcon,
} from "@phosphor-icons/react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, onDock } from "../lib/api";
import { traceFocus, traceKey, traceMark, tracePaint } from "../lib/trace";
import { middleEllipsis, quickPickIndex, rowPath, step } from "../lib/dock";
import type { DockKind, ResultItem } from "../lib/types";

/** What the list below the bar shows. */
type Mode = "search" | "favourites" | "recent" | "tools";

interface ToolItem {
  label: string;
  run: () => Promise<unknown>;
}

export function DockBar() {
  const [kind, setKind] = useState<DockKind | null>(null);
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState<Mode>("search");
  const [rows, setRows] = useState<ResultItem[]>([]);
  const [selected, setSelected] = useState(0);
  const [focused, setFocused] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const seq = useRef(0);

  const tools: ToolItem[] = [
    { label: "Open Wisp", run: () => api.dockOpenWisp(false) },
    { label: "Wisp settings", run: () => api.dockOpenWisp(true) },
    {
      label: kind === "explorer" ? "Turn off the bar in Explorer" : "Turn off the bar in file dialogs",
      run: async () => {
        const s = await api.getSettings();
        await api.setDockOptions(
          kind === "explorer" ? s.dialogBar.enabled : false,
          kind === "explorer" ? false : s.explorerBar.enabled,
          s.activationKey,
        );
      },
    },
  ];

  const reset = useCallback(() => {
    seq.current++;
    setQuery("");
    setMode("search");
    setRows([]);
    setSelected(0);
    setError(null);
  }, []);

  const load = useCallback((m: Mode, q: string) => {
    const mine = ++seq.current;
    const done = (items: ResultItem[]) => {
      if (mine !== seq.current) return;
      setRows(items);
      setSelected(0);
    };
    const fail = (e: unknown) => mine === seq.current && setError(String(e));
    if (m === "favourites" || m === "recent") api.dockList(m).then(done, fail);
    else if (m === "search") api.dockSearch(q).then(done, fail);
    else done([]);
  }, []);

  // Backend events: what the bar is docked to, going away, being focused.
  useEffect(() => {
    // The field keeps the page's focus while the window is hidden, so when
    // Windows hands the window the keyboard the caret is already in it: no
    // round trip through this page sits between the key and the field.
    inputRef.current?.focus();
    api.dockTarget().then(setKind, () => {});
    const subs = [
      onDock<DockKind>("target", (k) => {
        traceMark("dock", "page got the target event");
        tracePaint("dock", "painted (frame after target event)");
        setKind(k);
        reset();
      }),
      onDock("detached", reset),
      onDock("focus", () => {
        traceMark("dock-focus", "page got the event");
        inputRef.current?.focus();
        inputRef.current?.select();
        traceFocus("dock-focus", inputRef.current);
        tracePaint("dock-focus");
        load("search", inputRef.current?.value ?? "");
      }),
      getCurrentWindow().onFocusChanged(({ payload }) => {
        setFocused(payload);
        if (payload) {
          inputRef.current?.focus();
          load("search", inputRef.current?.value ?? "");
        } else {
          reset();
        }
      }),
    ];
    return () => subs.forEach((p) => p.then((unlisten) => unlisten()));
  }, [load, reset]);

  // The window is exactly the card; tell the backend how tall it is.
  useLayoutEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      api.dockFit(el.getBoundingClientRect().height).catch(() => {});
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const listed = mode === "tools" ? tools.length : rows.length;
  const open = focused && (mode !== "search" || rows.length > 0 || error !== null);

  const choose = useCallback(
    (item: ResultItem | undefined, direct: boolean) => {
      const path = item && rowPath(item);
      if (!path) return;
      setError(null);
      api.dockOpen(path, direct).then(reset, (e) => setError(String(e)));
    },
    [reset],
  );

  const showMode = (m: Mode) => {
    const next = mode === m ? "search" : m;
    setMode(next);
    setQuery("");
    setError(null);
    load(next, "");
    inputRef.current?.focus();
  };

  const onKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      traceKey("dock-focus");
      const quick = quickPickIndex(e);
      if (quick !== null) {
        e.preventDefault();
        if (mode === "tools") void tools[quick]?.run();
        else choose(rows[quick], false);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        reset();
        api.dockRelease();
      } else if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) {
        e.preventDefault();
        setSelected((s) => step(s, 1, listed));
      } else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) {
        e.preventDefault();
        setSelected((s) => step(s, -1, listed));
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (e.repeat) return;
        if (mode === "tools") void tools[selected]?.run();
        else choose(rows[selected], e.shiftKey);
      } else if (e.ctrlKey && e.key.toLowerCase() === "d" && mode !== "tools") {
        e.preventDefault();
        const path = rows[selected] && rowPath(rows[selected]);
        if (path) api.dockToggleFavourite(path).then(() => mode === "favourites" && load(mode, ""));
      }
    },
    [mode, rows, selected, listed, tools, choose, reset, load],
  );

  const change = (text: string) => {
    setQuery(text);
    setMode("search");
    setError(null);
    load("search", text);
  };

  const button = (m: Mode, label: string, Glyph: typeof StarIcon) => (
    <button
      type="button"
      className={`dock__button${mode === m ? " is-on" : ""}`}
      aria-label={label}
      aria-pressed={mode === m}
      title={label}
      // Keep the keyboard in the field.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => showMode(m)}
    >
      <Glyph size={18} weight={mode === m ? "fill" : "regular"} aria-hidden="true" />
    </button>
  );

  const empty =
    mode === "favourites"
      ? "No favourites yet. Press Ctrl+D on a folder to add one."
      : mode === "recent"
        ? "No recent folders yet."
        : query
          ? "Nothing found"
          : "";

  return (
    <div className="dock" ref={cardRef} onKeyDown={onKeyDown}>
      {open && (
        <ul className="dock__list" role="listbox" aria-label="Results">
          {mode === "tools"
            ? tools.map((t, i) => (
                <li
                  key={t.label}
                  role="option"
                  aria-selected={i === selected}
                  className={`dock__row${i === selected ? " is-selected" : ""}`}
                  onMouseEnter={() => setSelected(i)}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => void t.run()}
                >
                  <span className="dock__title">{t.label}</span>
                  <kbd>Ctrl {i + 1}</kbd>
                </li>
              ))
            : rows.map((item, i) => {
                const Glyph = item.kind === "folder" ? FolderIcon : FileIcon;
                return (
                  <li
                    key={item.id}
                    role="option"
                    aria-selected={i === selected}
                    className={`dock__row${i === selected ? " is-selected" : ""}`}
                    onMouseEnter={() => setSelected(i)}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => choose(item, false)}
                  >
                    <Glyph size={18} aria-hidden="true" />
                    <span className="dock__text">
                      <span className="dock__title">{item.title}</span>
                      <span className="dock__sub">{middleEllipsis(item.subtitle, 56)}</span>
                    </span>
                    <kbd>Ctrl {i + 1}</kbd>
                  </li>
                );
              })}
          {mode !== "tools" && rows.length === 0 && !error && empty && <li className="dock__empty">{empty}</li>}
          {error && <li className="dock__empty dock__empty--error">{error}</li>}
        </ul>
      )}
      <div className="dock__bar">
        <MagnifyingGlassIcon size={18} aria-hidden="true" className="dock__glass" />
        <input
          ref={inputRef}
          className="dock__input"
          value={query}
          onChange={(e) => change(e.target.value)}
          placeholder={kind === "explorer" ? "Search and jump" : "Search to jump here"}
          spellCheck={false}
          autoComplete="off"
          aria-label="Search files and folders"
        />
        {button("favourites", "Favourites", StarIcon)}
        {button("recent", "Recent folders", ClockCounterClockwiseIcon)}
        {button("tools", "Tools", WrenchIcon)}
      </div>
    </div>
  );
}
