import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  ArrowClockwise,
  ArrowLeft,
  Calculator,
  ClipboardText,
  Desktop,
  DownloadSimple,
  Eyedropper,
  FolderSimple,
  GearSix,
  Info as InfoIcon,
  Keyboard,
  Lightning,
  Minus,
  Power,
  RocketLaunch,
  ShieldCheck,
  SlidersHorizontal,
  Trash,
  WarningCircle,
  X,
} from "@phosphor-icons/react";
import { api, type Info, type Progress } from "./api";
import { Logo, Mark } from "./Logo";

type Screen = "welcome" | "options" | "installing" | "done" | "failed" | "uninstall" | "removed";

const TIPS: [ReactNode, string, string][] = [
  [<Calculator />, "c-calc", "Type a sum like 18% of 240 and Wisp answers as you type."],
  [<ClipboardText />, "c-clip", "Clipboard history: search what you copied, paste it again."],
  [<Eyedropper />, "c-color", "Left-click the tray icon for the colour picker and brightness."],
  [<FolderSimple />, "c-file", "Press Tab to jump from Apps to Files, then type part of a name."],
  [<Lightning />, "c-cmd", "Ctrl+K on a result: open its folder, copy the path, run as admin."],
];

export default function Setup() {
  const [info, setInfo] = useState<Info | null>(null);
  const [screen, setScreen] = useState<Screen>("welcome");
  const [removing, setRemoving] = useState(false);
  const [dir, setDir] = useState("");
  const [dirError, setDirError] = useState<string | null>(null);
  const [autostart, setAutostart] = useState(true);
  const [desktop, setDesktop] = useState(false);
  const [deleteData, setDeleteData] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const back = useRef<Screen>("welcome");

  useEffect(() => {
    api.info().then((i) => {
      setInfo(i);
      setDir(i.defaultDir);
      document.documentElement.dataset.glass = i.glass ? "on" : "off";
      if (i.mode === "uninstall") setScreen("uninstall");
      // Show the window once the first screen is painted.
      requestAnimationFrame(() => requestAnimationFrame(() => void api.ready()));
    });
  }, []);

  // While the installer runs, follow its progress.
  useEffect(() => {
    if (screen !== "installing") return;
    const timer = setInterval(async () => {
      const p = await api.progress();
      setProgress(p);
      if (p.state === "done") {
        clearInterval(timer);
        setTimeout(() => setScreen(removing ? "removed" : "done"), 400);
      } else if (p.state === "failed") {
        clearInterval(timer);
        setScreen("failed");
      } else if (p.state === "cancelled") {
        clearInterval(timer);
        setNotice("Windows didn't get permission, so nothing changed.");
        setScreen(back.current);
      }
    }, 200);
    return () => clearInterval(timer);
  }, [screen, removing]);

  async function start(from: Screen) {
    back.current = from;
    setNotice(null);
    setProgress(null);
    try {
      if (from === "uninstall") {
        setRemoving(true);
        await api.uninstall(deleteData);
      } else {
        setRemoving(false);
        await api.install(dir, autostart, desktop);
      }
      setScreen("installing");
    } catch (e) {
      setNotice(String(e));
    }
  }

  async function change() {
    const picked = await api.pickFolder(dir);
    if (!picked) return;
    try {
      setDir(await api.checkDir(picked));
      setDirError(null);
    } catch (e) {
      setDirError(String(e));
    }
  }

  if (!info) return null;
  const busy = screen === "installing";
  const action = !info.installed ? "Install" : info.installed.version === info.version ? "Reinstall" : "Update";
  const canInstall = info.hasPayload && !dirError;

  return (
    <div className="win glass">
      <header className="tbar">
        <Mark className="mark" />
        <span className="title">{screen === "uninstall" || removing ? "Uninstall Wisp" : "Wisp Setup"}</span>
        <span className="grow" onMouseDown={(e) => e.button === 0 && void api.window("drag")} />
        <button className="wc" aria-label="Minimise" onClick={() => api.window("minimize")}>
          <Minus />
        </button>
        <button className="wc close" aria-label="Close" disabled={busy} onClick={() => api.window("close")}>
          <X />
        </button>
      </header>

      {screen === "welcome" && (
        <section className="screen">
          <div className="body">
            <div className="hero">
              <span className="ambient" />
              <Logo className="logo build rise" size={96} rows />
              <h1 className="rise" style={{ ["--i" as string]: 3 }}>Wisp</h1>
              <p className="rise" style={{ ["--i" as string]: 4 }}>
                Apps, files, colours and quick tools, one keystroke away.
              </p>
              <div className="cta rise" style={{ ["--i" as string]: 5 }}>
                <button className="btn xl go" disabled={!canInstall} onClick={() => start("welcome")}>
                  <DownloadSimple />
                  {action}
                </button>
                <small>
                  {!info.hasPayload
                    ? "This build of Wisp Setup has no installer inside"
                    : info.installed && action === "Update"
                      ? `v${info.installed.version} installed · updates to v${info.version}`
                      : `v${info.version} · ${info.sizeMb} MB · for everyone on this PC`}
                </small>
              </div>
            </div>
          </div>
          <footer className="foot">
            <button className="btn ghost" onClick={() => setScreen("options")}>
              <SlidersHorizontal />
              Options
            </button>
            <span className="grow" />
            {notice ? (
              <span className="meta warn">
                <WarningCircle />
                {notice}
              </span>
            ) : (
              <span className="meta">
                Free and open source ·{" "}
                <button className="link" onClick={() => api.openLicence()}>
                  MIT licence
                </button>
              </span>
            )}
          </footer>
        </section>
      )}

      {screen === "options" && (
        <section className="screen">
          <div className="body">
            <div className="head rise">
              <button className="icon-btn" aria-label="Back" onClick={() => setScreen("welcome")}>
                <ArrowLeft />
              </button>
              <h2>Options</h2>
              <span className="sub">You can change all of these later in Settings</span>
            </div>
            <div className="panel rise" style={{ ["--i" as string]: 1 }}>
              <div className="row">
                <span className="well c-file">
                  <FolderSimple />
                </span>
                <div className="txt">
                  <b>Install location</b>
                  <span className={dirError ? "bad" : undefined}>{dirError ?? (info.installed ? "Where Wisp is installed now" : "For everyone on this PC")}</span>
                </div>
                <div className="path" title={dir}>
                  <span>{dir}</span>
                  <button className="btn sm" onClick={change} disabled={!!info.installed}>
                    Change
                  </button>
                </div>
              </div>
              <Toggle
                icon={<Power />}
                cat="c-sys"
                title="Start with Windows"
                sub="Wisp waits in the tray, ready for the hotkey"
                on={autostart}
                set={setAutostart}
              />
              <Toggle
                icon={<Desktop />}
                cat="c-app"
                title="Desktop shortcut"
                sub="Start menu entry is always added"
                on={desktop}
                set={setDesktop}
              />
              <div className="row">
                <span className="well c-cmd">
                  <Keyboard />
                </span>
                <div className="txt">
                  <b>Launch hotkey</b>
                  <span>
                    {info.hotkeyFree
                      ? "Opens Wisp from anywhere"
                      : info.installed
                        ? "Wisp already has it"
                        : "In use, maybe by PowerToys Run or Flow"}
                  </span>
                </div>
                <div className="hk">
                  {info.hotkeyFree || info.installed ? (
                    <span className="badge on">
                      <span className="dot" />
                      {info.hotkeyFree ? "Free" : "Set"}
                    </span>
                  ) : (
                    <span className="badge warn">
                      <span className="dot warn" />
                      In use
                    </span>
                  )}
                  <span className="keys lg">
                    <kbd>Alt</kbd>
                    <kbd>Space</kbd>
                  </span>
                </div>
              </div>
            </div>
          </div>
          <footer className="foot">
            {notice ? (
              <span className="meta warn">
                <WarningCircle />
                {notice}
              </span>
            ) : (
              <span className="meta">
                <ShieldCheck />
                Windows asks for permission once
              </span>
            )}
            <span className="grow" />
            <button className="btn ghost lg" onClick={() => setScreen("welcome")}>
              Back
            </button>
            <button className="btn lg go" disabled={!canInstall} onClick={() => start("options")}>
              <DownloadSimple />
              {action}
            </button>
          </footer>
        </section>
      )}

      {(screen === "installing" || screen === "failed") && (
        <Installing
          removing={removing}
          progress={progress}
          failed={screen === "failed"}
          retry={() => setScreen(back.current)}
        />
      )}

      {screen === "done" && (
        <section className="screen">
          <div className="body">
            <div className="done">
              <svg className="check rise" viewBox="0 0 52 52" aria-hidden="true">
                <circle cx="26" cy="26" r="24" />
                <path d="M16 27l7 7 13-15" />
              </svg>
              <h2 className="rise" style={{ ["--i" as string]: 1 }}>Wisp is ready</h2>
              <div className="press rise" style={{ ["--i" as string]: 2 }}>
                Press{" "}
                <span className="keys">
                  <kbd>Alt</kbd>
                  <span className="plus">+</span>
                  <kbd className="space">Space</kbd>
                </span>{" "}
                to start
              </div>
              <div className="cheat">
                <div className="panel rise" style={{ ["--i" as string]: 4 }}>
                  <span className="keys lg">
                    <kbd>Alt</kbd>
                    <kbd>Space</kbd>
                  </span>
                  <span>Open or hide Wisp</span>
                </div>
                <div className="panel rise" style={{ ["--i" as string]: 5 }}>
                  <span className="keys lg">
                    <kbd>Tab</kbd>
                  </span>
                  <span>Switch tool or filter</span>
                </div>
                <div className="panel rise" style={{ ["--i" as string]: 6 }}>
                  <span className="keys lg">
                    <kbd>Ctrl</kbd>
                    <kbd>K</kbd>
                  </span>
                  <span>Actions for the selected result</span>
                </div>
              </div>
            </div>
          </div>
          <footer className="foot">
            <span className="meta">
              <GearSix />
              Hotkey and startup live in Settings
            </span>
            <span className="grow" />
            <button className="btn ghost lg" onClick={() => api.window("close")}>
              Close
            </button>
            <button className="btn lg go" onClick={() => api.launch().catch((e) => setNotice(String(e)))}>
              <RocketLaunch />
              Launch Wisp
            </button>
          </footer>
        </section>
      )}

      {screen === "uninstall" && (
        <section className="screen">
          <div className="body">
            <div className="bye">
              <Logo className="logo rise" size={64} />
              <h2 className="rise" style={{ ["--i" as string]: 1 }}>Remove Wisp?</h2>
              <p className="rise" style={{ ["--i" as string]: 2 }}>
                Wisp will close and leave this PC. Your settings stay, so a reinstall picks up where you left off.
              </p>
              <div className="panel rise" style={{ ["--i" as string]: 3 }}>
                <Toggle
                  icon={<Trash />}
                  cat="c-clip"
                  title="Also delete my data"
                  sub="Settings, clipboard history and the file index"
                  on={deleteData}
                  set={setDeleteData}
                />
              </div>
            </div>
          </div>
          <footer className="foot">
            {notice ? (
              <span className="meta warn">
                <WarningCircle />
                {notice}
              </span>
            ) : (
              <span className="meta">
                <ShieldCheck />
                Windows asks for permission once
              </span>
            )}
            <span className="grow" />
            <button className="btn ghost lg" onClick={() => api.window("close")}>
              Keep Wisp
            </button>
            <button className="btn lg danger" disabled={!info.installed} onClick={() => start("uninstall")}>
              <Trash />
              Uninstall
            </button>
          </footer>
        </section>
      )}

      {screen === "removed" && (
        <section className="screen">
          <div className="body">
            <div className="bye">
              <Logo className="logo rise" size={64} />
              <h2 className="rise" style={{ ["--i" as string]: 1 }}>Wisp is gone</h2>
              <p className="rise" style={{ ["--i" as string]: 2 }}>
                {deleteData ? "Your data went with it." : "Your settings stay, in case you come back."}
              </p>
            </div>
          </div>
          <footer className="foot">
            <span className="grow" />
            <button className="btn lg" onClick={() => api.window("close")}>
              Close
            </button>
          </footer>
        </section>
      )}
    </div>
  );
}

function Toggle(props: {
  icon: ReactNode;
  cat: string;
  title: string;
  sub: string;
  on: boolean;
  set: (on: boolean) => void;
}) {
  return (
    <div className="row">
      <span className={`well ${props.cat}`}>{props.icon}</span>
      <div className="txt">
        <b>{props.title}</b>
        <span>{props.sub}</span>
      </div>
      <button
        className="switch"
        role="switch"
        aria-checked={props.on}
        aria-label={props.title}
        onClick={() => props.set(!props.on)}
      />
    </div>
  );
}

function Installing(props: { removing: boolean; progress: Progress | null; failed: boolean; retry: () => void }) {
  const [tip, setTip] = useState(0);
  const [out, setOut] = useState(false);
  useEffect(() => {
    if (props.failed) return;
    const timer = setInterval(() => {
      setOut(true);
      setTimeout(() => {
        setTip((t) => (t + 1) % TIPS.length);
        setOut(false);
      }, 280);
    }, 3200);
    return () => clearInterval(timer);
  }, [props.failed]);

  const pct = props.failed ? 100 : (props.progress?.pct ?? 0);
  const step = props.progress?.step || (props.removing ? "Removing Wisp" : "Waiting for Windows");
  const [icon, cat, text] = TIPS[tip];
  const verb = props.removing ? "uninstalled" : "installed";

  return (
    <section className={`screen${props.failed ? " failed" : ""}`}>
      <div className="body">
        <div className="inst">
          <Logo className="logo rise" size={64} rows />
          <h2 className="rise" style={{ ["--i" as string]: 1 }}>
            {props.failed ? `Wisp couldn't be ${verb}` : props.removing ? "Removing Wisp" : "Installing Wisp"}
          </h2>
          <div className="step rise" style={{ ["--i" as string]: 2 }}>
            {props.failed ? (props.progress?.error ?? "Something went wrong.") : step}
          </div>
          <div className="bar rise" style={{ ["--i" as string]: 3, ["--p" as string]: pct }}>
            <div className="fill" />
          </div>
          <div className="pct rise" style={{ ["--i" as string]: 3 }}>
            <span>{props.failed ? "" : `${Math.round(pct)}%`}</span>
            <span>{props.failed ? "" : pct < 90 ? "A few seconds" : "Almost done"}</span>
          </div>
          {props.failed ? (
            <div className="retry rise" style={{ ["--i" as string]: 5 }}>
              <button className="btn lg" onClick={props.retry}>
                <ArrowClockwise />
                Try again
              </button>
            </div>
          ) : (
            <div className="tip panel rise" style={{ ["--i" as string]: 5 }}>
              <span className={`well ${cat}`}>{icon}</span>
              <div className={`tt${out ? " out" : ""}`}>
                <small>TIP</small>
                <p>{text}</p>
              </div>
              <div className="dots">
                {TIPS.map((_, i) => (
                  <i key={i} className={i === tip ? "on" : undefined} />
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
      <footer className="foot">
        <span className="meta">
          <InfoIcon />
          {props.failed
            ? "Close anything using the Wisp folder, then try again."
            : "This takes a few seconds. You can't cancel while files are copied."}
        </span>
      </footer>
    </section>
  );
}
