import assert from "node:assert/strict";
import { test } from "node:test";
import { address, recentMonths } from "./fetch-data.mjs";

test("tries this month, then the one before", () => {
  assert.deepEqual(recentMonths(new Date("2026-05-31T12:00:00Z")), ["2026-05", "2026-04"]);
  assert.deepEqual(recentMonths(new Date("2026-01-01T00:00:00Z")), ["2026-01", "2025-12"]);
});

test("only a real month can end up in the address", () => {
  assert.equal(address("demo", "2026-05"), "https://download.db-ip.com/free/demo-2026-05.mmdb.gz");
  for (const month of ["2026-13", "2026-05/../x", "../x", "", undefined]) {
    assert.throws(() => address("demo", month), /isn't valid/);
  }
});
