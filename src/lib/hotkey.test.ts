import assert from "node:assert/strict";
import { test } from "node:test";
import { formatHotkey, hotkeyFromEvent } from "./hotkey.ts";

const key = (code: string, mods: Partial<KeyboardEvent> = {}) =>
  ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods }) as KeyboardEvent;

test("a chord is written the way the global-shortcut plugin reads it", () => {
  assert.equal(hotkeyFromEvent(key("ArrowUp", { ctrlKey: true, altKey: true })), "Ctrl+Alt+ArrowUp");
  assert.equal(hotkeyFromEvent(key("KeyC", { metaKey: true, shiftKey: true })), "Shift+Super+KeyC");
});

test("modifiers alone, bare keys and events without a code are not shortcuts", () => {
  assert.equal(hotkeyFromEvent(key("ControlLeft", { ctrlKey: true })), null);
  assert.equal(hotkeyFromEvent(key("KeyA")), null);
  assert.equal(hotkeyFromEvent(key("", { ctrlKey: true })), null);
  assert.equal(hotkeyFromEvent(key("F8")), "F8");
});

test("shortcuts are shown as key caps", () => {
  assert.deepEqual(formatHotkey("Ctrl+Alt+ArrowUp"), ["Ctrl", "Alt", "↑"]);
  assert.deepEqual(formatHotkey("Super+Shift+KeyC"), ["Win", "⇧", "C"]);
  assert.deepEqual(formatHotkey("Alt+Space"), ["Alt", "Space"]);
  assert.deepEqual(formatHotkey(""), []);
});
