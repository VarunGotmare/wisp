import assert from "node:assert/strict";
import { test } from "node:test";
import { atPercent, averagePercent, percent } from "./brightness.ts";
import type { Monitor } from "./types.ts";

const monitor = (value: number, min = 0, max = 100, supported = true): Monitor => ({
  id: String(value), name: "m", kind: "external", value, min, max, supported,
});

test("values are shown as a percentage of the monitor's own range", () => {
  assert.equal(percent(monitor(128, 0, 255)), 50);
  assert.equal(percent(monitor(30, 10, 50)), 50);
  assert.equal(percent(monitor(500)), 100);
  assert.equal(percent(monitor(0, 5, 100)), 0);
});

test("a percentage maps back onto the range", () => {
  assert.equal(atPercent(monitor(0, 0, 255), 50), 128);
  assert.equal(atPercent(monitor(0, 10, 50), 100), 50);
});

test("the shared slider shows the mean of the monitors that can be set", () => {
  assert.equal(averagePercent([monitor(20), monitor(60), monitor(100, 0, 100, false)]), 40);
  assert.equal(averagePercent([]), 0);
});
