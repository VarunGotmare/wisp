// The monitors and their brightness, live. Used by the flyout and Settings.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, onBrightnessChanged } from "./api";
import { atPercent } from "./brightness";
import type { Monitor } from "./types";

export function useMonitors() {
  const [monitors, setMonitors] = useState<Monitor[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Ids being dragged: the backend's echo must not move their thumb. */
  const dragging = useRef(new Set<string>());

  const load = useCallback(() => {
    api.brightnessList().then(setMonitors, (e) => setError(String(e)));
  }, []);

  useEffect(() => {
    load();
    const sub = onBrightnessChanged((next) =>
      setMonitors((old) => next.map((m) => (dragging.current.has(m.id) && old?.find((o) => o.id === m.id)) || m)),
    );
    return () => void sub.then((unlisten) => unlisten());
  }, [load]);

  const setOne = useCallback((m: Monitor, pct: number) => {
    const value = atPercent(m, pct);
    setMonitors((all) => all?.map((o) => (o.id === m.id ? { ...o, value } : o)) ?? null);
    api.brightnessSet(m.id, value).catch((e) => setError(String(e)));
  }, []);

  const setAll = useCallback((pct: number) => {
    setMonitors((all) => all?.map((m) => (m.supported ? { ...m, value: atPercent(m, pct) } : m)) ?? null);
    api.brightnessSetAll(pct).catch((e) => setError(String(e)));
  }, []);

  const drag = useCallback((id: string, on: boolean) => {
    if (on) dragging.current.add(id);
    else dragging.current.delete(id);
  }, []);

  return { monitors, error, setOne, setAll, drag, reload: load };
}
