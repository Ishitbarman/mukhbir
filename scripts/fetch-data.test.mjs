import assert from "node:assert/strict";
import { test } from "node:test";
import { recentMonths } from "./fetch-data.mjs";

test("tries this month, then the one before", () => {
  assert.deepEqual(recentMonths(new Date("2026-05-31T12:00:00Z")), ["2026-05", "2026-04"]);
  assert.deepEqual(recentMonths(new Date("2026-01-01T00:00:00Z")), ["2026-01", "2025-12"]);
});
