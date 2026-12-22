import assert from "node:assert/strict";
import { test } from "node:test";
import { isInside, landDots, places } from "./make-map.mjs";

const square = [[0, 0], [30, 0], [30, 30], [0, 30], [0, 0]];
const lake = [[10, 10], [20, 10], [20, 20], [10, 20], [10, 10]];

test("knows land from water, also inside a lake", () => {
  assert.equal(isInside(5, 5, [square, lake]), true);
  assert.equal(isInside(15, 15, [square, lake]), false);
  assert.equal(isInside(40, 5, [square, lake]), false);
});

test("puts dots only on land", () => {
  const dots = landDots([square], 10);
  assert.deepEqual(dots.map(([latitude]) => latitude), [5, 15, 25]);
  for (const [, ...longitudes] of dots) assert.ok(longitudes.every((value) => value >= 0 && value <= 30));
});

test("finds a place for each code and skips the ones that aren't countries", () => {
  const feature = (ISO_A2, ISO_A2_EH, LABEL_X) => ({ properties: { ISO_A2, ISO_A2_EH, LABEL_X, LABEL_Y: 1 } });
  const found = places([feature("-99", "FR", 2.55), feature("FR", "FR", 50), feature("-99", "XD", 3), feature("-99", "-99", 4)]);
  assert.deepEqual(found, { FR: [2.6, 1] });
});
