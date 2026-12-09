// Reads the file index status when something on screen shows it, and keeps
// reading only while it is still indexing (an idle index never wakes anything).
import { useEffect, useState } from "react";
import { api } from "./api";
import type { IndexStatus } from "./types";

export function useIndexStatus(active: boolean): IndexStatus | null {
  const [status, setStatus] = useState<IndexStatus | null>(null);
  useEffect(() => {
    if (!active) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = () =>
      api.indexStatus().then(
        (s) => {
          if (!live) return;
          setStatus(s);
          if (s.indexing) timer = setTimeout(read, 1500);
        },
        () => {},
      );
    read();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [active]);
  return status;
}

export function describeIndex(s: IndexStatus): string {
  if (s.backend !== "Wisp") return `${s.backend} · ${s.files.toLocaleString("en-GB")} entries`;
  const where = s.drives ? "all drives" : "your folders";
  const count = `${s.files.toLocaleString("en-GB")} files`;
  const text = s.indexing ? `indexing ${where} · ${count}` : `${where} · ${count}`;
  return text[0].toUpperCase() + text.slice(1);
}
