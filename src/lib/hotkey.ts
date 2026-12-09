// Converts keyboard events to the global-shortcut plugin's syntax
// (e.g. "Ctrl+Shift+KeyK", "Alt+Space") and back to something readable.

const MODIFIER_CODES = new Set([
  "ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
  "AltLeft", "AltRight", "MetaLeft", "MetaRight",
]);

/** Returns null while only modifiers are held, or if no modifier is used. */
export function hotkeyFromEvent(e: KeyboardEvent): string | null {
  // Synthetic key events can arrive without a code.
  if (!e.code || MODIFIER_CODES.has(e.code)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  // A bare key as a global hotkey would swallow normal typing.
  const isFunctionKey = /^F\d{1,2}$/.test(e.code);
  if (mods.length === 0 && !isFunctionKey) return null;
  return [...mods, e.code].join("+");
}

const KEY_NAMES: Record<string, string> = {
  Super: "Win",
  Shift: "⇧",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
};

export function formatHotkey(hotkey: string): string[] {
  return hotkey
    .split("+")
    .filter(Boolean)
    .map((part) => KEY_NAMES[part] ?? part.replace(/^Key(?=[A-Z]$)/, "").replace(/^Digit(?=\d$)/, ""));
}
