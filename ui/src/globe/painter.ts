// Draws the globe and the flat map on two canvases.
//
// "still" has the land and the lines. It's drawn again only when something changes. "moving"
// has the lights on top. This way, a quiet globe costs almost nothing.
import { arc, bend, bestView, flatProjection, globeProjection, toVector } from "./geometry";
import type { Point, Projection } from "./geometry";
import type { Destination } from "./destinations";
import { COLOURS, EVERY_MS, FRAMES_PER_SECOND, LINE_STAYS_MS, TRAVEL_MS } from "./look";
import { LAND } from "./places";
import type { Place } from "./places";

const DOTS = LAND.flatMap(([latitude, ...longitudes]) => longitudes.map((longitude) => toVector([longitude, latitude])));
const STEPS = 72;
const TAIL = 0.22;
const TURN_MS = 900;

export interface Scene {
  home: Place | undefined;
  destinations: Destination[];
  flat: boolean;
  /** No movement at all. */
  calm: boolean;
}

interface Line {
  place: Place;
  count: number;
  /** The connections we have already shown. A new one sends a light. */
  seen: Set<string>;
  route: Point[];
  end: Point;
  /** So that the lights don't all start together. */
  delay: number;
  newAt?: number;
  closedAt?: number;
}

interface Turn {
  from: Place;
  to: Place;
  start: number;
}

export class Painter {
  private readonly still: CanvasRenderingContext2D | null;
  private readonly moving: CanvasRenderingContext2D | null;
  private scene: Scene = { home: undefined, destinations: [], flat: false, calm: false };
  private readonly lines = new Map<string, Line>();
  private drawn = "";
  private middle: Place = [10, 20];
  private zoom = 1;
  private turning: Turn | undefined;
  private width = 0;
  private height = 0;
  private project: Projection = flatProjection(1, 1);
  private timer: ReturnType<typeof setTimeout> | undefined;
  private frame = 0;

  constructor(
    private readonly canvases: [still: HTMLCanvasElement, moving: HTMLCanvasElement],
    /** Called when places have moved on screen. */
    private readonly onMove: (find: (place: Place) => Point) => void,
  ) {
    [this.still, this.moving] = canvases.map((canvas) => canvas.getContext("2d"));
    document.addEventListener("visibilitychange", this.wake);
  }

  dispose() {
    document.removeEventListener("visibilitychange", this.wake);
    this.sleep();
  }

  show(scene: Scene) {
    const isFirst = this.drawn === "";
    const now = performance.now();
    const { home, destinations } = scene;
    const homeChanged = String(home) !== String(this.scene.home);
    this.scene = scene;
    const codes = new Set(destinations.map(({ code }) => code));
    for (const code of this.lines.keys()) if (!codes.has(code)) this.lines.delete(code);
    for (const { code, place, rows } of destinations) {
      const ids = new Set(rows.map((row) => row.id));
      const old = this.lines.get(code);
      const hasNew = !isFirst && [...ids].some((id) => !old?.seen.has(id));
      this.lines.set(code, {
        place,
        count: rows.length,
        seen: ids,
        route: old?.route ?? [],
        end: old?.end ?? { x: 0, y: 0, visible: false, depth: 0 },
        delay: old?.delay ?? (this.lines.size * 1700) % EVERY_MS,
        newAt: hasNew ? now : old?.newAt,
        closedAt: rows.length > 0 ? undefined : (old?.closedAt ?? now),
      });
    }
    if (this.turning && scene.calm) {
      this.sleep();
      this.turnTo(this.turning.to);
    }
    if (home && homeChanged) this.turnTo(bestView(home, destinations.map(({ place }) => place)));
    // The list comes every second, but mostly nothing in it has changed.
    const looks = JSON.stringify([home, scene.flat, destinations.map(({ code, rows }) => [code, rows.length])]);
    if (looks !== this.drawn) {
      this.drawn = looks;
      this.drawStill();
    }
    this.wake();
  }

  resize(width: number, height: number) {
    this.width = width;
    this.height = height;
    const scale = window.devicePixelRatio;
    for (const canvas of this.canvases) {
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
    }
    for (const context of [this.still, this.moving]) context?.setTransform(scale, 0, 0, scale, 0, 0);
    this.drawStill();
    this.wake();
  }

  /** Turns the globe by a distance on screen. */
  drag(x: number, y: number) {
    if (this.scene.flat) return;
    this.turning = undefined;
    const degrees = 180 / Math.PI / this.radius();
    const [longitude, latitude] = this.middle;
    this.middle = [longitude - x * degrees, Math.min(85, Math.max(-85, latitude + y * degrees))];
    this.redrawSoon();
  }

  zoomBy(factor: number) {
    if (this.scene.flat) return;
    this.zoom = Math.min(6, Math.max(0.7, this.zoom * factor));
    this.redrawSoon();
  }

  /** The country whose line or dot is at this point. */
  find(x: number, y: number): string | undefined {
    let best: string | undefined;
    let nearest = 9;
    for (const [code, { route, end }] of this.lines) {
      // Lines meet at home, so nobody can tell them apart there.
      const points = [...route.slice(STEPS / 4), end];
      points.forEach((point, index) => {
        const before = points[Math.max(0, index - 1)];
        const distance = distanceToLine({ x, y }, before, point);
        if (point.visible && before.visible && distance < nearest) [best, nearest] = [code, distance];
      });
    }
    return best;
  }

  private radius() {
    return Math.min(this.width, this.height) * 0.43 * this.zoom;
  }

  private turnTo(to: Place) {
    this.turning = undefined;
    if (this.scene.calm || this.drawn === "") this.middle = to;
    else this.turning = { from: this.middle, to, start: performance.now() };
    this.drawn = " "; // Draw again, even when nothing else has changed.
  }

  // Moving the mouse can ask for more frames than the screen shows.
  private redrawSoon() {
    this.frame ||= requestAnimationFrame((now) => {
      this.frame = 0;
      this.drawStill();
      this.drawMoving(now);
      this.wake();
    });
  }

  private sleep() {
    clearTimeout(this.timer);
    this.timer = undefined;
    cancelAnimationFrame(this.frame);
    this.frame = 0;
  }

  /** Keeps drawing for as long as something moves and the window can be seen. */
  private readonly wake = () => {
    if (document.hidden) return this.sleep();
    if (this.timer !== undefined || this.frame) return;
    const moves = this.turning !== undefined || (!this.scene.calm && this.lines.size > 0);
    if (!moves) return this.drawMoving(performance.now());
    const pause = this.turning ? 0 : 1000 / FRAMES_PER_SECOND - 8;
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.frame = requestAnimationFrame((now) => {
        this.frame = 0;
        if (this.turning) this.turn(this.turning, now);
        this.drawMoving(now);
        this.wake();
      });
    }, pause);
  };

  private turn({ from, to, start }: Turn, now: number) {
    const t = Math.min(1, Math.max(0, (now - start) / TURN_MS));
    const eased = 1 - (1 - t) ** 3;
    // The short way around, even across the date line.
    const across = ((((to[0] - from[0]) % 360) + 540) % 360) - 180;
    this.middle = [from[0] + across * eased, from[1] + (to[1] - from[1]) * eased];
    if (t === 1) this.turning = undefined;
    this.drawStill();
  }

  private drawStill() {
    const { home, flat } = this.scene;
    const [x, y, radius] = [this.width / 2, this.height / 2, this.radius()];
    const [longitude, latitude] = this.middle;
    this.project = flat
      ? flatProjection(this.width, this.height)
      : globeProjection({ longitude, latitude, x, y, radius });
    const start = home && this.project(toVector(home));
    for (const line of this.lines.values()) {
      line.end = this.project(toVector(line.place));
      if (!home || !start) line.route = [];
      else line.route = flat ? bend(start, line.end, STEPS) : arc(home, line.place, STEPS).map(this.project);
    }
    if (this.still) {
      this.still.clearRect(0, 0, this.width, this.height);
      if (!flat) drawBall(this.still, x, y, radius);
      this.drawLand(this.still, flat ? this.width / 460 : (radius * 2) / 230);
      if (start?.visible) drawGlow(this.still, start, Math.min(90, radius * 0.24));
      for (const line of this.lines.values()) if (line.count > 0) drawLine(this.still, line, start, 1);
    }
    this.onMove((place) => this.project(toVector(place)));
  }

  private drawLand(context: CanvasRenderingContext2D, size: number) {
    context.fillStyle = COLOURS.land;
    for (const vector of DOTS) {
      const { x, y, visible, depth } = this.project(vector);
      if (!visible) continue;
      // Dots near the edge are dimmer and smaller, which makes the globe look round.
      context.globalAlpha = this.scene.flat ? 0.6 : 0.22 + 0.68 * depth;
      const dot = size * (0.55 + 0.45 * depth);
      context.fillRect(x - dot / 2, y - dot / 2, dot, dot);
    }
    context.globalAlpha = 1;
  }

  private drawMoving(now: number) {
    const context = this.moving;
    if (!context) return;
    context.clearRect(0, 0, this.width, this.height);
    const { home, calm } = this.scene;
    const start = home && this.project(toVector(home));
    context.lineCap = "round";
    for (const line of this.lines.values()) {
      const { closedAt, newAt, end } = line;
      if (closedAt !== undefined) {
        const left = calm ? 1 : Math.max(0, 1 - (now - closedAt) / LINE_STAYS_MS);
        drawLine(context, line, start, left);
      }
      if (calm) continue;
      const sinceNew = newAt === undefined ? Infinity : now - newAt;
      if (sinceNew < TRAVEL_MS * 1.5) drawLight(context, line.route, sinceNew / TRAVEL_MS, 3.2);
      else if (closedAt === undefined) {
        drawLight(context, line.route, ((now + line.delay) % EVERY_MS) / TRAVEL_MS, 1.8);
      }
      // A ring opens where the new connection went.
      const ring = (sinceNew - (line.route.length > 0 ? TRAVEL_MS * 0.9 : 0)) / 1000;
      if (end.visible && ring > 0 && ring < 1) {
        context.globalAlpha = 1 - ring;
        context.strokeStyle = COLOURS.away;
        context.lineWidth = 1.5;
        context.beginPath();
        context.arc(end.x, end.y, 4 + 18 * ring, 0, 2 * Math.PI);
        context.stroke();
      }
    }
    context.globalAlpha = 1;
  }
}

function drawBall(context: CanvasRenderingContext2D, x: number, y: number, radius: number) {
  const air = context.createRadialGradient(x, y, radius * 0.97, x, y, radius * 1.16);
  air.addColorStop(0, faded(COLOURS.air, 40));
  air.addColorStop(0.25, faded(COLOURS.air, 13));
  air.addColorStop(1, faded(COLOURS.air, 0));
  context.fillStyle = air;
  circle(context, x, y, radius * 1.16);
  const sea = context.createRadialGradient(x - radius * 0.35, y - radius * 0.4, radius * 0.1, x, y, radius);
  sea.addColorStop(0, COLOURS.sea);
  sea.addColorStop(1, COLOURS.seaEdge);
  context.fillStyle = sea;
  circle(context, x, y, radius);
}

function drawGlow(context: CanvasRenderingContext2D, { x, y }: Point, size: number) {
  const glow = context.createRadialGradient(x, y, 0, x, y, size);
  glow.addColorStop(0, faded(COLOURS.home, 53));
  glow.addColorStop(0.3, faded(COLOURS.home, 20));
  glow.addColorStop(1, faded(COLOURS.home, 0));
  context.fillStyle = glow;
  circle(context, x, y, size);
  context.fillStyle = COLOURS.home;
  circle(context, x, y, 3.5);
}

function drawLine(context: CanvasRenderingContext2D, line: Line, start: Point | undefined, strength: number) {
  const { route, end, count } = line;
  if (start && route.length > 0) {
    const colour = context.createLinearGradient(start.x, start.y, end.x, end.y);
    colour.addColorStop(0, COLOURS.home);
    colour.addColorStop(1, COLOURS.away);
    context.strokeStyle = colour;
    context.lineCap = "round";
    context.lineJoin = "round";
    const width = 1.1 + 0.35 * Math.log2(Math.max(1, count));
    // A wide faint line under a thin bright one looks like a soft glow.
    for (const [extra, alpha] of [[5, 0.1], [0, 0.75]]) {
      context.globalAlpha = alpha * strength;
      context.lineWidth = width + extra;
      trace(context, route);
    }
  }
  // At home, the glow already shows where it is.
  const isAtHome = start !== undefined && route.length === 0;
  if (end.visible && !isAtHome) {
    context.globalAlpha = strength;
    context.fillStyle = COLOURS.away;
    circle(context, end.x, end.y, 3);
  }
  context.globalAlpha = 1;
}

/** A bright head with a fading tail. `t` is how far it is: 0 at home, 1 at the other end. */
function drawLight(context: CanvasRenderingContext2D, route: Point[], t: number, width: number) {
  if (route.length === 0 || t > 1 + TAIL) return;
  const PIECES = 10;
  context.strokeStyle = "#ffffff";
  for (let piece = 0; piece < PIECES; piece++) {
    const from = at(route, t - TAIL * (1 - piece / PIECES));
    const to = at(route, t - TAIL * (1 - (piece + 1) / PIECES));
    if (!from.visible || !to.visible) continue;
    context.globalAlpha = 0.85 * ((piece + 1) / PIECES) ** 2;
    context.lineWidth = width * (0.4 + (0.6 * piece) / PIECES);
    context.beginPath();
    context.moveTo(from.x, from.y);
    context.lineTo(to.x, to.y);
    context.stroke();
  }
}

function at(route: Point[], t: number): Point {
  const position = Math.min(1, Math.max(0, t)) * (route.length - 1);
  const [a, b] = [route[Math.floor(position)], route[Math.ceil(position)]];
  const part = position % 1;
  return { ...a, x: a.x + (b.x - a.x) * part, y: a.y + (b.y - a.y) * part, visible: a.visible && b.visible };
}

/** How far a point is from the straight piece between `a` and `b`. */
function distanceToLine({ x, y }: { x: number; y: number }, a: Point, b: Point): number {
  const [dx, dy] = [b.x - a.x, b.y - a.y];
  const along = ((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy || 1);
  const t = Math.min(1, Math.max(0, along));
  return Math.hypot(a.x + dx * t - x, a.y + dy * t - y);
}

/** Works with every way to write a colour, such as "orange" and "#ffb454". */
const faded = (colour: string, percent: number) => `color-mix(in srgb, ${colour} ${percent}%, transparent)`;

function trace(context: CanvasRenderingContext2D, route: Point[]) {
  context.beginPath();
  let wasVisible = false;
  for (const { x, y, visible } of route) {
    if (visible && wasVisible) context.lineTo(x, y);
    else context.moveTo(x, y);
    wasVisible = visible;
  }
  context.stroke();
}

function circle(context: CanvasRenderingContext2D, x: number, y: number, radius: number) {
  context.beginPath();
  context.arc(x, y, radius, 0, 2 * Math.PI);
  context.fill();
}
