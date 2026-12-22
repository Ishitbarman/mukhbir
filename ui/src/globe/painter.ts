// Draws the globe. The land has its own canvas, because it changes only when the globe turns.
import { arc, globeProjection, toVector } from "./geometry";
import type { Point, Vector } from "./geometry";
import { LAND } from "./places";
import type { Place } from "./places";

const DOTS = LAND.flatMap(([latitude, ...longitudes]) => longitudes.map((longitude) => toVector([longitude, latitude])));

export interface Scene {
  home: Place | undefined;
  lines: { code: string; place: Place }[];
}

export class Painter {
  private scene: Scene = { home: undefined, lines: [] };
  private middle: Place = [0, 20];
  private width = 0;
  private height = 0;

  constructor(
    private readonly land: HTMLCanvasElement,
    private readonly lines: HTMLCanvasElement,
    /** Called when places have moved on screen. */
    private readonly onMove: (project: (place: Place) => Point) => void,
  ) {}

  show(scene: Scene) {
    this.scene = scene;
    this.draw();
  }

  lookAt(place: Place) {
    this.middle = place;
    this.draw();
  }

  resize(width: number, height: number) {
    this.width = width;
    this.height = height;
    const scale = window.devicePixelRatio;
    for (const canvas of [this.land, this.lines]) {
      canvas.width = width * scale;
      canvas.height = height * scale;
      canvas.getContext("2d")?.scale(scale, scale);
    }
    this.draw();
  }

  private draw() {
    const radius = Math.min(this.width, this.height) * 0.42;
    const project = globeProjection({
      longitude: this.middle[0],
      latitude: this.middle[1],
      x: this.width / 2,
      y: this.height / 2,
      radius,
    });
    const land = this.land.getContext("2d");
    const lines = this.lines.getContext("2d");
    if (land && lines) {
      land.clearRect(0, 0, this.width, this.height);
      land.fillStyle = "#3b4d57";
      for (const dot of DOTS) {
        const point = project(dot);
        if (point.visible) land.fillRect(point.x - 1, point.y - 1, 2, 2);
      }
      lines.clearRect(0, 0, this.width, this.height);
      if (this.scene.home) for (const { place } of this.scene.lines) stroke(lines, arc(this.scene.home, place, 64), project);
    }
    this.onMove((place) => project(toVector(place)));
  }
}

function stroke(context: CanvasRenderingContext2D, path: Vector[], project: (vector: Vector) => Point) {
  context.strokeStyle = "#ffb454";
  context.beginPath();
  let wasVisible = false;
  for (const vector of path) {
    const { x, y, visible } = project(vector);
    if (visible && wasVisible) context.lineTo(x, y);
    else context.moveTo(x, y);
    wasVisible = visible;
  }
  context.stroke();
}
