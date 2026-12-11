// Wisp's Settings window (design/settings-app.html): a glass shell, a sidebar of
// seven sections, grouped rows. Changes apply at once; there is no Save button.
import {
  AppWindowIcon,
  ArrowsInIcon,
  EyedropperIcon,
  InfoIcon,
  KeyboardIcon,
  MagnifyingGlassIcon,
  MinusIcon,
  SlidersHorizontalIcon,
  SquareIcon,
  SunIcon,
  XIcon,
  type Icon,
} from "@phosphor-icons/react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { WispMark } from "../components/WispMark";
import { api } from "../lib/api";
import type { ShortcutStatuses } from "../lib/types";
import { traceMark, tracePaint } from "../lib/trace";
import { useSettings } from "../lib/useSettings";
import { About, Brightness, Colour, Explorer, General, Search, Shortcuts, type Ctx } from "./pages";

type Section = "general" | "search" | "explorer" | "color" | "brightness" | "shortcuts" | "about";

const NAV: { id: Section; label: string; icon: Icon; cat: string; words: string; gap?: boolean }[] = [
  { id: "general", label: "General", icon: SlidersHorizontalIcon, cat: "c-sys", words: "startup theme accent dark light launcher hotkey" },
  { id: "search", label: "Search & files", icon: MagnifyingGlassIcon, cat: "c-file", words: "files everything index backend excluded folders drives" },
  { id: "explorer", label: "Explorer & dialogs", icon: AppWindowIcon, cat: "c-app", words: "explorer dialog bar open save activation key" },
  { id: "color", label: "Colour picker", icon: EyedropperIcon, cat: "c-color", words: "colour color picker format hex rgb copy" },
  { id: "brightness", label: "Brightness", icon: SunIcon, cat: "c-calc", words: "brightness monitor dim link step ddc" },
  { id: "shortcuts", label: "Shortcuts", icon: KeyboardIcon, cat: "c-cmd", words: "shortcuts hotkeys keys keyboard" },
  { id: "about", label: "About", icon: InfoIcon, cat: "c-sys", words: "about version github reset diagnostics update updates upgrade" },
];
// A thin rule after these, as in the mockup.
const RULE_AFTER = new Set<Section>(["explorer", "brightness"]);

const isSection = (s: string | null): s is Section => NAV.some((n) => n.id === s);

export default function Settings() {
  const [settings, setSettings] = useSettings();
  const [section, setSection] = useState<Section>(() => {
    const wanted = new URLSearchParams(location.search).get("section");
    return isSection(wanted) ? wanted : "general";
  });
  const [recording, setRecording] = useState<string | null>(null);
  const [shortcuts, setShortcuts] = useState<ShortcutStatuses | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [find, setFind] = useState("");
  const [version, setVersion] = useState("");
  const [maximised, setMaximised] = useState(false);
  /** Counts times the window was put away: the page starts afresh behind it. */
  const [epoch, setEpoch] = useState(0);
  const scroll = useRef<HTMLDivElement>(null);
  const findBox = useRef<HTMLInputElement>(null);

  const refreshShortcuts = useCallback(() => void api.shortcutStatus().then(setShortcuts, () => {}), []);

  useEffect(() => {
    refreshShortcuts();
    api.appInfo().then((i) => setVersion(i.version), () => {});
    // The window is kept (hidden) when closed, so it opens at once; what it
    // shows is reset while nobody is looking.
    const subs = [
      listen<string>("settings://section", (e) => isSection(e.payload) && setSection(e.payload)),
      listen("settings://hidden", () => {
        setEpoch((n) => n + 1);
        setSection("general");
        setFind("");
        setError(null);
        setRecording(null);
        refreshShortcuts();
      }),
      listen("settings://shown", () => {
        traceMark("settings", "page got the event");
        tracePaint("settings");
        refreshShortcuts();
      }),
    ];
    return () => subs.forEach((p) => void p.then((unlisten) => unlisten()));
  }, [refreshShortcuts]);

  // Maximised: square corners, edge to edge (see win/backdrop.rs).
  useEffect(() => {
    const win = getCurrentWindow();
    const sync = () =>
      void win.isMaximized().then((max) => {
        setMaximised(max);
        if (max) document.documentElement.dataset.maximized = "";
        else delete document.documentElement.dataset.maximized;
      });
    sync();
    const sub = win.onResized(sync);
    return () => void sub.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    scroll.current?.scrollTo({ top: 0 });
  }, [section]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (recording) return;
      if (e.key === "Escape") void getCurrentWindow().close();
      else if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        findBox.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [recording]);

  const apply = useCallback(
    (change: Promise<unknown>) =>
      change.then(
        (s) => {
          setError(null);
          if (s && typeof s === "object" && "hotkey" in s) setSettings(s as never);
        },
        (e) => setError(String(e)),
      ),
    [setSettings],
  );

  const needle = find.trim().toLowerCase();
  const visible = needle ? NAV.filter((n) => `${n.label} ${n.words}`.toLowerCase().includes(needle)) : NAV;

  const ctx: Ctx | null = settings && {
    settings,
    apply,
    fail: (e) => setError(String(e)),
    recording,
    record: setRecording,
    shortcuts,
    refreshShortcuts,
  };
  const win = getCurrentWindow();

  return (
    <div className="win glass" role="application" aria-label="Wisp settings">
      <aside className="side">
        <div className="side-top" data-tauri-drag-region>
          <span className="mark">
            <WispMark />
          </span>
          <b>Wisp</b>
          <em>Settings</em>
        </div>
        <label className="find">
          <MagnifyingGlassIcon />
          <input
            ref={findBox}
            value={find}
            placeholder="Find a setting"
            aria-label="Find a setting"
            onChange={(e) => setFind(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && visible[0]) {
                setSection(visible[0].id);
                setFind("");
              } else if (e.key === "Escape" && find) {
                e.stopPropagation();
                setFind("");
              }
            }}
          />
          <kbd>Ctrl</kbd>
          <kbd>F</kbd>
        </label>
        <nav className="nav" aria-label="Sections">
          {visible.map((n) => (
            <span key={n.id} style={{ display: "contents" }}>
              <button
                className={`nav-item ${n.cat}`}
                aria-current={section === n.id ? "page" : undefined}
                onClick={() => setSection(n.id)}
              >
                <n.icon weight={section === n.id ? "fill" : "regular"} />
                {n.label}
              </button>
              {!needle && RULE_AFTER.has(n.id) && <div className="nav-sep" />}
            </span>
          ))}
          {visible.length === 0 && <div className="nav-empty">Nothing matches “{find}”.</div>}
        </nav>
        <div className="side-foot">
          <span className="tx">
            <b>Wisp {version}</b>
          </span>
        </div>
      </aside>

      <section className="main">
        <div className="titlebar">
          <span className="drag" data-tauri-drag-region />
          <div className="caption">
            <button aria-label="Minimise" onClick={() => void win.minimize()}>
              <MinusIcon />
            </button>
            <button aria-label="Maximise" onClick={() => void win.toggleMaximize()}>
              {maximised ? <ArrowsInIcon /> : <SquareIcon />}
            </button>
            <button aria-label="Close" onClick={() => void win.close()}>
              <XIcon />
            </button>
          </div>
        </div>
        <div className="scroll" ref={scroll}>
          {error && <div className="note err">{error}</div>}
          {ctx && (
            <Fragment key={epoch}>
              {section === "general" && <General ctx={ctx} />}
              {section === "search" && <Search ctx={ctx} />}
              {section === "explorer" && <Explorer ctx={ctx} />}
              {section === "color" && <Colour ctx={ctx} />}
              {section === "brightness" && <Brightness ctx={ctx} />}
              {section === "shortcuts" && <Shortcuts ctx={ctx} />}
              {section === "about" && <About ctx={ctx} />}
            </Fragment>
          )}
        </div>
      </section>
    </div>
  );
}
