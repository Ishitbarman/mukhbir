import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { row } from "../testing";
import type { ConnectionRow } from "../types";
import { overview } from "./destinations";
import { Painter } from "./painter";
import { placeOf } from "./places";

let clears: number[];
let hidden: boolean;
let painter: Painter;

/** Accepts every drawing call, and counts how often each canvas starts again. */
function canvas(index: number): HTMLCanvasElement {
  const gradient = { addColorStop: () => undefined };
  const context = new Proxy<Record<string, unknown>>(
    {},
    {
      get: (target, name) => {
        if (name === "clearRect") return () => clears[index]++;
        return typeof name === "string" && name in target ? target[name] : () => gradient;
      },
    },
  );
  const element = document.createElement("canvas");
  element.getContext = (() => context) as unknown as typeof element.getContext;
  return element;
}

const japan = row({ id: "1", countryCode: "JP", country: "Japan" });
const brazil = row({ id: "2", countryCode: "BR", country: "Brazil" });
const show = (rows: ConnectionRow[], changes = {}) => {
  const { destinations } = overview(rows);
  painter.show({ home: placeOf("PT"), destinations, flat: false, calm: false, ...changes });
};
/** How often each canvas was drawn during this time. */
function during(ms: number): [still: number, moving: number] {
  clears = [0, 0];
  vi.advanceTimersByTime(ms);
  return [clears[0], clears[1]];
}

beforeEach(() => {
  vi.useFakeTimers();
  clears = [0, 0];
  hidden = false;
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  painter = new Painter([canvas(0), canvas(1)], () => undefined);
  painter.resize(800, 600);
});

afterEach(() => {
  painter.dispose();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

test("moves the lights without drawing the land again", () => {
  show([japan]);
  const [still, moving] = during(1000);
  expect(still).toBe(0);
  expect(moving).toBeGreaterThan(15);
  expect(moving).toBeLessThan(40);
});

test("the same list again draws nothing new, and a change draws once", () => {
  show([japan]);
  clears = [0, 0];
  show([{ ...japan }]);
  expect(clears[0]).toBe(0);
  show([japan, brazil]);
  expect(clears[0]).toBe(1);
});

test("stops while the window is hidden, and goes on afterwards", () => {
  show([japan]);
  hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  expect(during(5000)).toEqual([0, 0]);
  show([japan]);
  expect(during(5000)[1]).toBe(0);
  hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  expect(during(1000)[1]).toBeGreaterThan(15);
});

test("reduced motion moves nothing, even when home changes", () => {
  show([japan], { calm: true });
  show([japan], { calm: true, home: placeOf("NZ") });
  expect(during(5000)).toEqual([0, 0]);
});

test("turning on reduced motion stops a turn that is under way", () => {
  show([japan]);
  show([japan], { home: placeOf("NZ") });
  during(200);
  show([japan], { calm: true, home: placeOf("NZ") });
  expect(during(5000)).toEqual([0, 0]);
});

test("stops for good when it's thrown away", () => {
  show([japan]);
  painter.dispose();
  expect(during(5000)).toEqual([0, 0]);
});

test("finds the country at a point on its line", () => {
  let find: ((place: readonly [number, number]) => { x: number; y: number }) | undefined;
  painter.dispose();
  painter = new Painter([canvas(0), canvas(1)], (next) => (find = next));
  painter.resize(800, 600);
  show([brazil]);
  const brazilOnScreen = find?.(placeOf("BR") ?? [0, 0]);
  expect(painter.find(brazilOnScreen?.x ?? 0, brazilOnScreen?.y ?? 0)).toBe("BR");
  expect(painter.find(1, 1)).toBeUndefined();
});

test("a line can be clicked anywhere, even when zoomed in", () => {
  show([brazil], { calm: true });
  painter.zoomBy(6);
  during(100);
  const { route } = painter["lines"].get("BR") ?? { route: [] };
  const shown = route.slice(20).filter(({ visible }) => visible);
  expect(shown.length).toBeGreaterThan(10);
  for (let i = 1; i < shown.length; i++) {
    const [x, y] = [(shown[i - 1].x + shown[i].x) / 2, (shown[i - 1].y + shown[i].y) / 2];
    expect(painter.find(x, y)).toBe("BR");
  }
});
