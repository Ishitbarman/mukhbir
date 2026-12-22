// The maths that puts a place on the globe onto the flat screen.
import type { Place } from "./places";

export type Vector = readonly [x: number, y: number, z: number];
/** Which place faces the viewer, where the middle of the globe is, and how large it is. */
export interface View {
  longitude: number;
  latitude: number;
  x: number;
  y: number;
  radius: number;
}
export interface Point {
  x: number;
  y: number;
  /** False when the globe is in front of it. */
  visible: boolean;
}

const RADIANS = Math.PI / 180;

/** A place as an arrow from the middle of a globe with radius 1. */
export function toVector([longitude, latitude]: Place): Vector {
  const [l, p] = [longitude * RADIANS, latitude * RADIANS];
  return [Math.cos(p) * Math.cos(l), Math.cos(p) * Math.sin(l), Math.sin(p)];
}

const dot = (a: Vector, b: Vector) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/** Turns arrows into points on screen, for one view. */
export function globeProjection({ longitude, latitude, x, y, radius }: View): (vector: Vector) => Point {
  const [l, p] = [longitude * RADIANS, latitude * RADIANS];
  const right: Vector = [-Math.sin(l), Math.cos(l), 0];
  const up: Vector = [-Math.sin(p) * Math.cos(l), -Math.sin(p) * Math.sin(l), Math.cos(p)];
  const forward: Vector = [Math.cos(p) * Math.cos(l), Math.cos(p) * Math.sin(l), Math.sin(p)];
  return (vector) => {
    const across = dot(vector, right);
    const above = dot(vector, up);
    const outside = across * across + above * above > 1;
    return { x: x + across * radius, y: y - above * radius, visible: outside || dot(vector, forward) > 0 };
  };
}

/** The shortest way between two places, as a curve that rises above the globe. */
export function arc(from: Place, to: Place, steps: number): Vector[] {
  const [a, b] = [toVector(from), toVector(to)];
  const angle = Math.acos(Math.min(1, Math.max(-1, dot(a, b))));
  if (angle < 1e-6) return [];
  // Long lines rise higher, so that they clear the globe.
  const rise = 0.04 + 0.14 * angle;
  return Array.from({ length: steps + 1 }, (_, index) => {
    const t = index / steps;
    // Exactly opposite places have no single shortest way, and sin(angle) would be 0.
    const divisor = Math.max(1e-6, Math.sin(angle));
    const [wa, wb] = [Math.sin((1 - t) * angle) / divisor, Math.sin(t * angle) / divisor];
    const height = 1 + rise * Math.sin(Math.PI * t);
    return [0, 1, 2].map((axis) => (a[axis] * wa + b[axis] * wb) * height) as unknown as Vector;
  });
}
