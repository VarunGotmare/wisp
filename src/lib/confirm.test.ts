// Run with `npm test` (Node's own runner, no extra packages).
import assert from "node:assert/strict";
import { test } from "node:test";
import { CONFIRM_DELAY_MS, confirmStep } from "./confirm.ts";

const armed = { id: "system:shutdown", at: 1000 };
const later = armed.at + CONFIRM_DELAY_MS;

test("the first press arms", () => {
  assert.equal(confirmStep(null, armed.id, false, 1000), "arm");
  assert.equal(confirmStep(armed, "system:restart", false, later), "arm");
});

test("a held key never confirms, however long", () => {
  for (const now of [1030, later, later + 60_000]) {
    assert.equal(confirmStep(armed, armed.id, true, now), "ignore");
  }
  assert.equal(confirmStep(null, armed.id, true, 1000), "ignore");
});

test("a second press too soon is ignored", () => {
  assert.equal(confirmStep(armed, armed.id, false, later - 1), "ignore");
});

test("a fresh press after the delay runs", () => {
  assert.equal(confirmStep(armed, armed.id, false, later), "run");
});
