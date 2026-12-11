// Update state shared by the flyout pill and Settings > About. The backend
// checks on startup and every 6 hours; installing goes through the updater
// plugin, which runs the installer (passive) and then Wisp restarts.
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useState } from "react";
import { api, onUpdateStatus } from "./api";
import type { UpdateInfo } from "./types";

export async function installUpdate(): Promise<void> {
  const update = await check();
  if (!update) throw new Error("Wisp is up to date.");
  await update.downloadAndInstall();
  await relaunch();
}

export function useUpdate() {
  const [available, setAvailable] = useState<UpdateInfo | null>(null);
  const [installing, setInstalling] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    api.updateStatus().then((u) => live && setAvailable(u), () => {});
    const sub = onUpdateStatus((u) => live && setAvailable(u));
    return () => {
      live = false;
      void sub.then((unlisten) => unlisten());
    };
  }, []);

  const install = useCallback(() => {
    setInstalling(true);
    setProblem(null);
    installUpdate().catch((e) => {
      setInstalling(false);
      setProblem(String(e));
    });
  }, []);

  return { available, setAvailable, installing, problem, setProblem, install };
}
