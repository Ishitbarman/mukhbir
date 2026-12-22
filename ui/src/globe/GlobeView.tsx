import { useCallback, useEffect, useRef } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import { count } from "../rows";
import type { Overview } from "./destinations";
import type { Point } from "./geometry";
import { placeLabels } from "./labels";
import { Painter } from "./painter";
import { placeOf } from "./places";
import type { Place } from "./places";

/** Which connections to list beside the globe: a country code, or one of these two. */
export const UNKNOWN = "unknown";
export const HOME_NETWORK = "home network";

interface Props {
  overview: Overview;
  home: string | null;
  flat: boolean;
  /** No movement. */
  calm: boolean;
  isDemo: boolean;
  onOpen: (group: string) => void;
}

/** Pixels per key press. */
const KEYS: Partial<Record<string, [number, number]>> = {
  ArrowLeft: [40, 0],
  ArrowRight: [-40, 0],
  ArrowUp: [0, 40],
  ArrowDown: [0, -40],
};

export function GlobeView({ overview, home, flat, calm, isDemo, onOpen }: Props) {
  const { destinations, unknown, homeNetwork } = overview;
  const still = useRef<HTMLCanvasElement>(null);
  const moving = useRef<HTMLCanvasElement>(null);
  const labels = useRef<HTMLDivElement>(null);
  const painter = useRef<Painter>(null);
  const find = useRef<(place: Place) => Point>(null);
  const pointedAt = useRef<string>(undefined);
  const grabbed = useRef<{ x: number; y: number; moved: number }>(null);

  const arrange = useCallback(() => {
    if (labels.current && find.current) placeLabels(labels.current, find.current, pointedAt.current);
  }, []);

  useEffect(() => {
    if (!still.current || !moving.current || !labels.current) return;
    const box = labels.current;
    const created = new Painter([still.current, moving.current], (next) => {
      find.current = next;
      arrange();
    });
    painter.current = created;
    const watcher = new ResizeObserver(() => created.resize(box.clientWidth, box.clientHeight));
    watcher.observe(box);
    // React can't stop the page from scrolling here, because it listens passively.
    const zoom = (event: WheelEvent) => {
      event.preventDefault();
      created.zoomBy(Math.exp(-event.deltaY / 600));
    };
    const area = box.parentElement;
    area?.addEventListener("wheel", zoom, { passive: false });
    return () => {
      area?.removeEventListener("wheel", zoom);
      watcher.disconnect();
      created.dispose();
    };
  }, [arrange]);

  useEffect(() => {
    painter.current?.show({ home: placeOf(home), destinations, flat, calm });
    arrange();
  }, [home, destinations, flat, calm, arrange]);

  const position = (event: PointerEvent) => {
    const area = event.currentTarget.getBoundingClientRect();
    return [event.clientX - area.left, event.clientY - area.top] as const;
  };

  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    const [x, y] = position(event);
    const start = grabbed.current;
    if (start) {
      const [dx, dy] = [x - start.x, y - start.y];
      grabbed.current = { x, y, moved: start.moved + Math.hypot(dx, dy) };
      painter.current?.drag(dx, dy);
      return;
    }
    const code = painter.current?.find(x, y);
    if (code === pointedAt.current) return;
    pointedAt.current = code;
    event.currentTarget.classList.toggle("pointing", code !== undefined);
    arrange();
  };

  const onPointerUp = (event: PointerEvent) => {
    const start = grabbed.current;
    grabbed.current = null;
    if (!start || start.moved > 5) return;
    const code = painter.current?.find(...position(event));
    if (code) onOpen(code);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const step = KEYS[event.key];
    if (step) painter.current?.drag(...step);
    else if (event.key === "+" || event.key === "=") painter.current?.zoomBy(1.2);
    else if (event.key === "-") painter.current?.zoomBy(1 / 1.2);
    else return;
    event.preventDefault();
  };

  const isEmpty = destinations.length === 0;
  return (
    <div className="globe">
      <div
        className="surface"
        role="group"
        aria-label={flat ? "Map of connections" : "Globe of connections. Arrow keys turn it, plus and minus zoom."}
        tabIndex={0}
        onKeyDown={onKeyDown}
        onPointerDown={(event) => {
          const [x, y] = position(event);
          grabbed.current = { x, y, moved: 0 };
          event.currentTarget.setPointerCapture?.(event.pointerId);
        }}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => (grabbed.current = null)}
      >
        <canvas ref={still} />
        <canvas ref={moving} />
      </div>
      <div className="labels" ref={labels}>
        {destinations.map(({ code, name, rows }) => (
          <button
            key={code}
            type="button"
            className={rows.length > 0 ? "label" : "label closed"}
            data-code={code}
            title={`${name}: ${rows.length > 0 ? count(rows.length, "connection") : "just closed"}`}
            onClick={() => onOpen(code)}
          >
            <span>{name}</span> <b>{rows.length || "closed"}</b>
          </button>
        ))}
      </div>
      {home === null && (
        <p className="hint">Choose your home country above to draw the lines. Mukhbir never looks it up online.</p>
      )}
      {home !== null && isEmpty && <p className="hint">No open connection to a known country right now.</p>}
      <div className="counters">
        <button type="button" onClick={() => onOpen(UNKNOWN)}>
          <b>{unknown.length}</b> unknown location
        </button>
        <button type="button" onClick={() => onOpen(HOME_NETWORK)}>
          <b>{homeNetwork.length}</b> on your network
        </button>
      </div>
      {isDemo && <p className="demo corner">Demo: made-up connections</p>}
    </div>
  );
}
