import assert from "node:assert/strict";
import { test } from "node:test";
import { isAllowed } from "./check-npm-licences.mjs";

const allowed = new Set(["MIT", "ISC"]);

test("accepts allowed licences and choices", () => {
  for (const licence of ["MIT", "(MIT OR GPL-3.0)", "GPL-3.0 OR MIT", "MIT AND ISC"]) {
    assert.equal(isAllowed(licence, allowed), true, licence);
  }
});

test("rejects everything else", () => {
  const grouped = "(MIT OR ISC) AND (GPL-3.0-only OR AGPL-3.0-only)";
  for (const licence of [grouped, undefined, "", "GPL-3.0", "MIT AND GPL-3.0", "GPL-3.0 AND (A OR MIT OR B)", "SEE LICENSE IN x"]) {
    assert.equal(isAllowed(licence, allowed), false, String(licence));
  }
});
