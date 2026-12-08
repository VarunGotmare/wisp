// Scopes behind the tool strip and the `/name` token in the search field.
import type { ResultItem, Scope } from "./types";

/** `key`: Alt plus this opens the tool. A new tool is a new entry here. */
export const SCOPES: { id: Scope; label: string; key: string; cat: string; hint: string }[] = [
  { id: "all", label: "All", key: "0", cat: "fg", hint: "Search everything" },
  { id: "apps", label: "Apps", key: "A", cat: "app", hint: "Installed applications" },
  { id: "files", label: "Files", key: "F", cat: "file", hint: "Files and folders on this PC" },
  { id: "commands", label: "Commands", key: "P", cat: "cmd", hint: "System commands" },
  { id: "color", label: "Colour", key: "C", cat: "color", hint: "Pick, convert and copy colours" },
];

type KeyPress = Pick<KeyboardEvent, "key" | "code" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "getModifierState">;

/** The tool an Alt+letter chord opens, if any. */
export function scopeForKey(e: KeyPress): Scope | null {
  // AltGr arrives as Ctrl+Alt and types characters: never a shortcut.
  if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.getModifierState("AltGraph")) return null;
  // The letter on the key cap; by position on layouts without Latin letters.
  const pressed = /^[a-z0-9]$/i.test(e.key) ? e.key : e.code.replace(/^(Key|Digit)/, "");
  return SCOPES.find((s) => s.key === pressed.toUpperCase())?.id ?? null;
}

export function nextScope(current: Scope, step: 1 | -1): Scope {
  const i = SCOPES.findIndex((s) => s.id === current);
  return SCOPES[(i + step + SCOPES.length) % SCOPES.length].id;
}

/** "/files kit" → ["files", "kit"]. Null until the name is followed by a space. */
export function parseScopeToken(text: string): [Scope, string] | null {
  const m = /^\/(\w+)\s+(.*)$/.exec(text);
  const scope = m && SCOPES.find((s) => s.id === m[1].toLowerCase() && s.id !== "all");
  return m && scope ? [scope.id, m[2]] : null;
}

/** Rows offered while the query is a bare "/…". Each takes an argument. */
export function scopeRows(query: string): ResultItem[] {
  const typed = query.slice(1).toLowerCase();
  return SCOPES.filter((s) => s.id !== "all" && s.id.startsWith(typed)).map((s) => ({
    id: `scope:${s.id}`,
    title: `/${s.id}`,
    subtitle: s.hint,
    kind: "scope",
    action: { type: "scope", scope: s.id },
    actions: [],
    icon: null,
    confirm: null,
    completion: `/${s.id} `,
  }));
}
