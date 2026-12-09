// The current settings, kept in step with changes made in any window.
import { useEffect, useState } from "react";
import { api, onSettingsChanged } from "./api";
import type { Settings } from "./types";

export function useSettings(): [Settings | null, (s: Settings) => void] {
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => {
    let live = true;
    api.getSettings().then((s) => live && setSettings(s), () => {});
    const sub = onSettingsChanged((s) => live && setSettings(s));
    return () => {
      live = false;
      void sub.then((unlisten) => unlisten());
    };
  }, []);
  return [settings, setSettings];
}
