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
  /** 1 in the middle of the globe, 0 at its edge. */
  depth: number;
}
export type Projection = (vector: Vector) => Point;

const RADIANS = Math.PI / 180;

/** A place as an arrow from the middle of a globe with radius 1. */
export function toVector([longitude, latitude]: Place): Vector {
  const [l, p] = [longitude * RADIANS, latitude * RADIANS];
  return [Math.cos(p) * Math.cos(l), Math.cos(p) * Math.sin(l), Math.sin(p)];
}

const dot = (a: Vector, b: Vector) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/** Turns arrows into points on screen, for one view. */
export function globeProjection({ longitude, latitude, x, y, radius }: View): Projection {
  const [l, p] = [longitude * RADIANS, latitude * RADIANS];
  const right: Vector = [-Math.sin(l), Math.cos(l), 0];
  const up: Vector = [-Math.sin(p) * Math.cos(l), -Math.sin(p) * Math.sin(l), Math.cos(p)];
  const forward: Vector = [Math.cos(p) * Math.cos(l), Math.cos(p) * Math.sin(l), Math.sin(p)];
  return (vector) => {
    const across = dot(vector, right);
    const above = dot(vector, up);
    const depth = dot(vector, forward);
    const outside = across * across + above * above > 1;
    return { x: x + across * radius, y: y - above * radius, visible: outside || depth > 0, depth };
  };
}

/** The flat map leaves out Antarctica and the empty far north. */
const [NORTH, SOUTH] = [84, -57];
/** Makes shapes in the middle latitudes look natural. */
const STRETCH = 1.2;

export function flatProjection(width: number, height: number): Projection {
  const scale = Math.min((width * 0.96) / 360, (height * 0.92) / ((NORTH - SOUTH) * STRETCH));
  const middle = (NORTH + SOUTH) / 2;
  return ([x, y, z]) => {
    const longitude = Math.atan2(y, x) / RADIANS;
    const latitude = Math.asin(Math.min(1, Math.max(-1, z / Math.hypot(x, y, z)))) / RADIANS;
    return {
      x: width / 2 + longitude * scale,
      y: height / 2 - (latitude - middle) * STRETCH * scale,
      visible: latitude > SOUTH && latitude < NORTH,
      depth: 1,
    };
  };
}

/** A line on the flat map, bent upwards so that lines to the same side stay apart. */
export function bend(from: Point, to: Point, steps: number): Point[] {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  if (distance < 1) return [];
  const top = { x: (from.x + to.x) / 2, y: Math.min(from.y, to.y) - distance * 0.22 };
  return Array.from({ length: steps + 1 }, (_, index) => {
    const t = index / steps;
    const [a, b, c] = [(1 - t) ** 2, 2 * t * (1 - t), t ** 2];
    return { ...from, x: a * from.x + b * top.x + c * to.x, y: a * from.y + b * top.y + c * to.y, visible: true };
  });
}

/** Where to look so that home and most of its lines are in front. */
export function bestView(home: Place, others: Place[]): Place {
  const pull = others.map(toVector);
  const mixed = toVector(home).map((value, axis) => {
    const sum = pull.reduce((total, vector) => total + vector[axis], 0);
    return value + (0.7 * sum) / Math.max(1, pull.length);
  });
  const longitude = Math.atan2(mixed[1], mixed[0]) / RADIANS;
  const latitude = Math.atan2(mixed[2], Math.hypot(mixed[0], mixed[1])) / RADIANS;
  // Straight above home, every line would look straight. A little lower, they curve.
  return [longitude, Math.min(38, Math.max(-38, latitude - 12))];
}

/** The shortest way between two places, as a curve that rises above the globe. */
export function arc(from: Place, to: Place, steps: number): Vector[] {
  const [a, b] = [toVector(from), toVector(to)];
  const angle = Math.acos(Math.min(1, Math.max(-1, dot(a, b))));
  if (angle < 1e-6) return [];
  const side = sideways(a, b);
  // Long lines rise higher, so that they clear the globe.
  const rise = 0.04 + 0.14 * angle;
  return Array.from({ length: steps + 1 }, (_, index) => {
    const t = index / steps;
    const height = 1 + rise * Math.sin(Math.PI * t);
    return mix(a, Math.cos(t * angle) * height, side, Math.sin(t * angle) * height);
  });
}

/** The direction in which to leave `a` to reach `b`. */
function sideways(a: Vector, b: Vector): Vector {
  // Exactly opposite places have no single shortest way, so any direction is right.
  const spare: Vector = Math.abs(a[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0];
  for (const target of [b, spare]) {
    const side = mix(target, 1, a, -dot(a, target));
    const length = Math.hypot(...side);
    if (length > 1e-6) return mix(side, 1 / length, side, 0);
  }
  return spare;
}

const mix = (a: Vector, howMuchA: number, b: Vector, howMuchB: number): Vector => [
  a[0] * howMuchA + b[0] * howMuchB,
  a[1] * howMuchA + b[1] * howMuchB,
  a[2] * howMuchA + b[2] * howMuchB,
];
