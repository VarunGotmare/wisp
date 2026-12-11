// Keep awake and the Sound card for the tray flyout.
import {
  CaretDownIcon,
  CheckIcon,
  MicrophoneIcon,
  SpeakerHighIcon,
  SpeakerLowIcon,
  SpeakerSimpleHighIcon,
  SpeakerSlashIcon,
} from "@phosphor-icons/react";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { timeLeft } from "../lib/awake";
import type { AudioDevice, AudioState, AwakeStatus } from "../lib/types";

/** Collapses to nothing (height and opacity ease) and stays out of the tab order. */
export function Fold({ open, children }: { open: boolean; children: React.ReactNode }) {
  return (
    <div className="fold" data-open={open} inert={!open}>
      <div className="fold-inner">{children}</div>
    </div>
  );
}

/** One "Quick settings" slider: a leading icon or button, thin track with a round thumb, value. */
export function QsSlider({
  value,
  label,
  disabled,
  lead,
  onChange,
  onDrag,
}: {
  value: number;
  label: string;
  disabled?: boolean;
  lead: React.ReactNode;
  onChange: (pct: number) => void;
  onDrag?: (on: boolean) => void;
}) {
  // While dragging, the fill and thumb follow the pointer with no easing.
  const [dragging, setDragging] = useState(false);
  const hold = (on: boolean) => {
    setDragging(on);
    onDrag?.(on);
  };
  return (
    <div className="qs-row">
      {lead}
      <div className={`qs${dragging ? " dragging" : ""}`} style={{ "--v": value } as React.CSSProperties}>
        <div className="fill" />
        <div className="thumb" />
        <input
          type="range"
          min={0}
          max={100}
          value={value}
          disabled={disabled}
          aria-label={label}
          onChange={(e) => onChange(Number(e.target.value))}
          onPointerDown={() => hold(true)}
          onPointerUp={() => hold(false)}
          onPointerCancel={() => hold(false)}
          onBlur={() => hold(false)}
        />
      </div>
      <span className="pct">{disabled ? "n/a" : `${value}%`}</span>
    </div>
  );
}

/** Keep awake state, the time left (ticks only while on) and the duration picker. */
export function useKeepAwake() {
  const [status, setStatus] = useState<AwakeStatus>({ on: false, until: null });
  const [picking, setPicking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    api.awakeStatus().then(setStatus, () => {});
    const changed = listen<AwakeStatus>("awake://changed", (e) => setStatus(e.payload));
    const shown = listen("flyout://shown", () => {
      setNow(Date.now());
      setPicking(false);
      api.awakeStatus().then(setStatus, () => {});
    });
    return () => {
      void changed.then((u) => u());
      void shown.then((u) => u());
    };
  }, []);

  const timed = status.on && status.until !== null;
  useEffect(() => {
    if (!timed) return;
    setNow(Date.now());
    const t = window.setInterval(() => setNow(Date.now()), 15_000);
    return () => window.clearInterval(t);
  }, [timed, status.until]);

  const start = (minutes: number | null) =>
    api.awakeStart(minutes).then(
      (s) => {
        setStatus(s);
        setPicking(false);
        setProblem(null);
      },
      (e) => setProblem(String(e)),
    );
  const stop = () =>
    api.awakeStop().then(
      (s) => {
        setStatus(s);
        setProblem(null);
      },
      (e) => setProblem(String(e)),
    );

  const left = !status.on ? null : status.until === null ? "On" : timeLeft(status.until, now);
  return { status, left, picking, setPicking, problem, start, stop };
}

/** Sends only the newest value while one is in flight, so a drag cannot land out of order. */
function useLatest(send: (v: number) => Promise<unknown>, onError: (e: unknown) => void) {
  const busy = useRef(false);
  const next = useRef<number | null>(null);
  return useCallback(
    (v: number) => {
      next.current = v;
      if (busy.current) return;
      const pump = () => {
        const value = next.current;
        if (value === null) {
          busy.current = false;
          return;
        }
        next.current = null;
        busy.current = true;
        send(value).then(pump, (e) => {
          onError(e);
          pump();
        });
      };
      pump();
    },
    [send, onError],
  );
}

/** Output and input device pickers plus the default output's volume and mute. */
export function SoundCard() {
  const [state, setState] = useState<AudioState | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [open, setOpen] = useState<"out" | "in" | null>(null);
  const dragging = useRef(false);

  const reload = useCallback(() => {
    api.audioState().then(
      (s) => {
        // Keep the slider where the pointer is while dragging.
        setState((old) => (dragging.current && old ? { ...s, volume: old.volume } : s));
        setProblem(null);
      },
      (e) => setProblem(String(e)),
    );
  }, []);

  useEffect(() => {
    reload();
    let timer = 0;
    const later = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(reload, 150);
    };
    const changed = listen("audio://changed", later);
    const shown = listen("flyout://shown", () => {
      setOpen(null);
      reload();
    });
    return () => {
      window.clearTimeout(timer);
      void changed.then((u) => u());
      void shown.then((u) => u());
    };
  }, [reload]);

  const fail = useCallback((e: unknown) => setProblem(String(e)), []);
  const sendVolume = useLatest(api.audioSetVolume, fail);

  const setVolume = (v: number) => {
    setState((s) => s && { ...s, volume: v, muted: v === 0 ? s.muted : false });
    sendVolume(v);
    if (state?.muted && v > 0) api.audioSetMute(false).catch(fail);
  };
  const toggleMute = () => {
    if (!state) return;
    const muted = !state.muted;
    setState({ ...state, muted });
    api.audioSetMute(muted).catch((e) => {
      setState((s) => s && { ...s, muted: !muted });
      fail(e);
    });
  };
  const choose = (d: AudioDevice, input: boolean) => {
    setOpen(null);
    if (d.default) return;
    api.audioSetDefault(d.id, input).then(reload, (e) => {
      fail(e);
      reload();
    });
  };

  const volume = state?.volume ?? null;
  const muted = state?.muted ?? false;
  const SpeakerNow = muted || volume === 0 ? SpeakerSlashIcon : (volume ?? 0) < 50 ? SpeakerLowIcon : SpeakerHighIcon;

  return (
    <div className="card" aria-label="Sound">
      <div className="card-h">
        <span className="well c-sound">
          <SpeakerHighIcon />
        </span>
        <span className="t">Sound</span>
      </div>
      {state === null && !problem && <div className="hint-line">Looking for audio devices…</div>}
      {problem && <div className="hint-line err">{problem}</div>}
      {state && (
        <>
          <Picker
            kind="Output"
            icon={<SpeakerSimpleHighIcon />}
            devices={state.outputs}
            open={open === "out"}
            onOpen={(on) => setOpen(on ? "out" : null)}
            onChoose={(d) => choose(d, false)}
          />
          {state.inputs.length > 0 && (
            <Picker
              kind="Input"
              icon={<MicrophoneIcon />}
              devices={state.inputs}
              open={open === "in"}
              onOpen={(on) => setOpen(on ? "in" : null)}
              onChoose={(d) => choose(d, true)}
            />
          )}
          <QsSlider
            label="Volume"
            value={volume ?? 0}
            disabled={volume === null}
            onChange={setVolume}
            onDrag={(on) => (dragging.current = on)}
            lead={
              <button
                className="qs-lead"
                aria-pressed={muted}
                aria-label={muted ? "Unmute" : "Mute"}
                title={muted ? "Unmute" : "Mute"}
                disabled={volume === null}
                onClick={toggleMute}
              >
                <SpeakerNow />
              </button>
            }
          />
        </>
      )}
    </div>
  );
}

function Picker({
  kind,
  icon,
  devices,
  open,
  onOpen,
  onChoose,
}: {
  kind: string;
  icon: React.ReactNode;
  devices: AudioDevice[];
  open: boolean;
  onOpen: (on: boolean) => void;
  onChoose: (d: AudioDevice) => void;
}) {
  const current = devices.find((d) => d.default);
  return (
    <div className="dev">
      <button
        className="dev-now"
        aria-expanded={open}
        aria-label={`${kind} device: ${current?.name ?? "none"}`}
        disabled={devices.length === 0}
        onClick={() => onOpen(!open)}
      >
        {icon}
        <em>{kind}</em>
        <b>{current?.name ?? (devices.length ? "No default" : "None connected")}</b>
        <CaretDownIcon className="caret" />
      </button>
      <Fold open={open}>
        <div className="dev-list" role="listbox" aria-label={`${kind} devices`}>
          {devices.map((d) => (
            <button key={d.id} role="option" aria-selected={d.default} className="dev-item" onClick={() => onChoose(d)}>
              <span>{d.name}</span>
              {d.default && <CheckIcon />}
            </button>
          ))}
        </div>
      </Fold>
    </div>
  );
}
