import { expect, test } from "vitest";
import { arc, bend, bestView, flatProjection, globeProjection, toVector } from "./geometry";
import type { Place } from "./places";

const view = { longitude: 0, latitude: 0, x: 100, y: 100, radius: 50 };

test("puts places where they belong on the globe", () => {
  const project = globeProjection(view);
  const at = (place: Place) => project(toVector(place));
  expect(at([0, 0])).toMatchObject({ x: 100, y: 100, visible: true, depth: 1 });
  expect(at([90, 0]).x).toBeCloseTo(150);
  expect(at([0, 90]).y).toBeCloseTo(50); // North is up.
  expect(at([45, 0]).x).toBeGreaterThan(100); // East is right.
  expect(at([180, 0]).visible).toBe(false);
});

test("a line starts and ends on the ground, and rises in between", () => {
  const [from, to]: Place[] = [[-9, 39], [139, 36]];
  const path = arc(from, to, 10);
  const height = path.map((vector) => Math.hypot(...vector));
  expect(path).toHaveLength(11);
  toVector(from).forEach((value, axis) => expect(path[0][axis]).toBeCloseTo(value));
  toVector(to).forEach((value, axis) => expect(path[10][axis]).toBeCloseTo(value));
  expect(Math.max(...height)).toBe(height[5]);
  expect(height[5]).toBeGreaterThan(1.1);
});

test("a line to the same place, or to the opposite side, is never broken", () => {
  expect(arc([10, 20], [10, 20], 10)).toEqual([]);
  for (const [from, to] of [[[0, 0], [180, 0]], [[0, 90], [0, -90]], [[30, 40], [-150, -40]]] as [Place, Place][]) {
    const path = arc(from, to, 10);
    toVector(from).forEach((value, axis) => expect(path[0][axis]).toBeCloseTo(value));
    toVector(to).forEach((value, axis) => expect(path[10][axis]).toBeCloseTo(value));
    for (const vector of path) expect(Math.hypot(...vector)).toBeGreaterThan(0.999);
  }
});

test("the flat map keeps everything inside the window", () => {
  const project = flatProjection(800, 400);
  for (const place of [[-179, 80], [179, -50], [0, 0]] as Place[]) {
    const { x, y, visible } = project(toVector(place));
    expect(visible).toBe(true);
    expect(x > 0 && x < 800 && y > 0 && y < 400).toBe(true);
  }
  expect(project(toVector([0, -80])).visible).toBe(false);
});

test("a line on the flat map connects both ends", () => {
  const project = flatProjection(800, 400);
  const [from, to] = [project(toVector([0, 0])), project(toVector([100, 20]))];
  const path = bend(from, to, 8);
  expect(path[0]).toMatchObject({ x: from.x, y: from.y });
  expect(path[8]).toMatchObject({ x: to.x, y: to.y });
  expect(bend(from, from, 8)).toEqual([]);
});

test("the first view always has home in front", () => {
  const homes: Place[] = [[79, 23], [-97, 39], [174, -41], [0, 85]];
  for (const home of homes) {
    for (const others of [[], [[-97, 39]], [[-100, -30], [80, 60]], [[home[0] + 180, -home[1]]]] as Place[][]) {
      const [longitude, latitude] = bestView(home, others);
      const project = globeProjection({ ...view, longitude, latitude });
      expect(project(toVector(home)).depth).toBeGreaterThan(0.1);
    }
  }
});
