// Puts the country names beside their dots, and hides the ones that would overlap.
import type { Point } from "./geometry";
import { placeOf } from "./places";
import type { Place } from "./places";

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const GAP = 5;

/** Busy countries come first, so they keep their label. The one being pointed at always shows. */
export function placeLabels(box: HTMLElement, find: (place: Place) => Point, pointedAt: string | undefined) {
  const labels = [...box.children].filter((child) => child instanceof HTMLElement);
  labels.sort((a, b) => Number(b.dataset.code === pointedAt) - Number(a.dataset.code === pointedAt));
  const taken: Box[] = [];
  for (const label of labels) {
    const place = placeOf(label.dataset.code ?? null);
    if (!place) continue;
    const { x, y, visible } = find(place);
    const [width, height] = [label.offsetWidth, label.offsetHeight];
    const fits = x + GAP + width < box.clientWidth;
    const left = Math.round(fits ? x + GAP : x - GAP - width);
    const top = Math.round(y - height / 2);
    const area = { left, top, right: left + width, bottom: top + height };
    const isFree = taken.every((other) => !overlap(area, other));
    const shown = visible && isFree;
    if (shown) taken.push(area);
    label.style.transform = `translate(${left}px, ${top}px)`;
    label.style.visibility = shown ? "visible" : "hidden";
  }
}

export function overlap(a: Box, b: Box): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}
