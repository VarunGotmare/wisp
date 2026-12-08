// Scopes behind the filter chips and the `/name` token in the search field.
import type { ResultItem, Scope } from "./types";

export const SCOPES: { id: Scope; label: string; cat: string; hint: string }[] = [
  { id: "all", label: "All", cat: "fg", hint: "Search everything" },
  { id: "apps", label: "Apps", cat: "app", hint: "Installed applications" },
  { id: "files", label: "Files", cat: "file", hint: "Files and folders on this PC" },
  { id: "commands", label: "Commands", cat: "cmd", hint: "System commands" },
  { id: "color", label: "Colour", cat: "color", hint: "Pick, convert and copy colours" },
];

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
