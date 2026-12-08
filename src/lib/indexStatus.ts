// Polls the file index while something on screen shows it.
import { useEffect, useState } from "react";
import { api } from "./api";
import type { IndexStatus } from "./types";

export function useIndexStatus(active: boolean): IndexStatus | null {
  const [status, setStatus] = useState<IndexStatus | null>(null);
  useEffect(() => {
    if (!active) return;
    const read = () => api.indexStatus().then(setStatus, () => {});
    read();
    const timer = setInterval(read, 1500);
    return () => clearInterval(timer);
  }, [active]);
  return status;
}

export function describeIndex(s: IndexStatus): string {
  if (s.backend !== "Kit") return `${s.backend} · ${s.files.toLocaleString("en-GB")} entries`;
  const where = s.drives ? "all drives" : "your folders";
  const count = `${s.files.toLocaleString("en-GB")} files`;
  const text = s.indexing ? `indexing ${where} · ${count}` : `${where} · ${count}`;
  return text[0].toUpperCase() + text.slice(1);
}
