import { expect, test } from "vitest";
import type { Point } from "./geometry";
import { placeLabels } from "./labels";

/** Three labels: the first two at the same place, the third behind the globe. */
function shown(pointedAt?: string): string[] {
  const box = document.createElement("div");
  Object.defineProperty(box, "clientWidth", { value: 500 });
  for (const code of ["DE", "CH", "JP"]) {
    const label = document.createElement("button");
    label.dataset.code = code;
    Object.defineProperties(label, { offsetWidth: { value: 80 }, offsetHeight: { value: 20 } });
    box.append(label);
  }
  const find = ([longitude]: readonly [number, number]): Point => ({ x: 100, y: 100, visible: longitude < 100, depth: 1 });
  placeLabels(box, find, pointedAt);
  return [...box.querySelectorAll("button")].filter((label) => label.style.visibility === "visible").map((label) => label.dataset.code ?? "");
}

test("hides labels that would overlap or are behind the globe", () => {
  expect(shown()).toEqual(["DE"]);
});

test("the one being pointed at wins", () => {
  expect(shown("CH")).toEqual(["CH"]);
});
