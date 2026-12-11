import assert from "node:assert/strict";
import { test } from "node:test";
import { timeLeft } from "./awake.ts";

const MIN = 60_000;

test("rounds up to the next minute", () => {
  assert.equal(timeLeft(29 * MIN + 1, 0), "30 min");
  assert.equal(timeLeft(10, 0), "1 min");
});

test("shows hours past 59 minutes", () => {
  assert.equal(timeLeft(60 * MIN, 0), "1 h");
  assert.equal(timeLeft(65 * MIN, 0), "1 h 5");
  assert.equal(timeLeft(120 * MIN, 0), "2 h");
});

test("never shows less than a minute, even when overdue", () => {
  assert.equal(timeLeft(0, 5 * MIN), "1 min");
});
