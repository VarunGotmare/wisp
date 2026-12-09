import assert from "node:assert/strict";
import test from "node:test";
import { middleEllipsis, quickPickIndex, rowPath, step } from "./dock.ts";

test("Ctrl+1..9 pick rows, other chords do not", () => {
  const key = (code: string, extra = {}) => ({ ctrlKey: true, altKey: false, shiftKey: false, code, key: "", ...extra });
  assert.equal(quickPickIndex(key("Digit1")), 0);
  assert.equal(quickPickIndex(key("Digit9")), 8);
  assert.equal(quickPickIndex(key("Numpad3")), 2);
  assert.equal(quickPickIndex(key("Digit0")), null);
  assert.equal(quickPickIndex(key("Digit1", { ctrlKey: false })), null);
  assert.equal(quickPickIndex(key("Digit1", { altKey: true })), null);
  assert.equal(quickPickIndex(key("KeyA")), null);
  // No scan code: the character is used.
  assert.equal(quickPickIndex(key("", { key: "4" })), 3);
  assert.equal(quickPickIndex(key("", { key: "a" })), null);
});

test("selection wraps", () => {
  assert.equal(step(0, -1, 3), 2);
  assert.equal(step(2, 1, 3), 0);
  assert.equal(step(0, 1, 0), 0);
});

test("long paths keep both ends", () => {
  assert.equal(middleEllipsis("C:/a", 20), "C:/a");
  const out = middleEllipsis("C:/Users/someone/Documents/Projects/kit/src", 24);
  assert.equal(out.length, 24);
  assert.ok(out.startsWith("C:/Users") && out.endsWith("kit/src") && out.includes("…"));
});

test("only launch rows have a path", () => {
  const base = { id: "x", title: "t", subtitle: "", kind: "folder", actions: [], icon: null, confirm: null } as const;
  assert.equal(rowPath({ ...base, action: { type: "launch", target: "C:/x" } }), "C:/x");
  assert.equal(rowPath({ ...base, action: { type: "copy", text: "x" } }), null);
});
