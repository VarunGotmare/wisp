import assert from "node:assert/strict";
import { test } from "node:test";
import { nextScope, parseScopeToken, scopeForKey } from "./scopes.ts";

const press = (key: string, code: string, mods: { ctrl?: boolean; altGr?: boolean; alt?: boolean } = {}) => ({
  key,
  code,
  altKey: mods.alt ?? true,
  ctrlKey: mods.ctrl ?? false,
  metaKey: false,
  shiftKey: false,
  getModifierState: (m: string) => m === "AltGraph" && (mods.altGr ?? false),
});

test("Alt+letter opens a tool", () => {
  assert.equal(scopeForKey(press("f", "KeyF")), "files");
  assert.equal(scopeForKey(press("c", "KeyC")), "color");
  assert.equal(scopeForKey(press("0", "Digit0")), "all");
  // AZERTY: the A cap sits where QWERTY has Q.
  assert.equal(scopeForKey(press("a", "KeyQ")), "apps");
  // Cyrillic: fall back to the key's position.
  assert.equal(scopeForKey(press("а", "KeyF")), "files");
});

test("AltGr, Ctrl+Alt and other keys are ignored", () => {
  assert.equal(scopeForKey(press("c", "KeyC", { ctrl: true })), null);
  assert.equal(scopeForKey(press("c", "KeyC", { altGr: true })), null);
  assert.equal(scopeForKey(press("c", "KeyC", { alt: false })), null);
  assert.equal(scopeForKey(press("x", "KeyX")), null);
  assert.equal(scopeForKey(press("1", "Digit1")), null);
  assert.equal(scopeForKey(press("F4", "F4")), null);
});

test("Tab walks the strip both ways and /scope tokens parse", () => {
  assert.equal(nextScope("all", 1), "apps");
  assert.equal(nextScope("all", -1), "color");
  assert.deepEqual(parseScopeToken("/files kit"), ["files", "kit"]);
  assert.equal(parseScopeToken("/files"), null);
});
