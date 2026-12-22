import { useEffect, useRef } from "react";
import type { Settings } from "../types";
import type { Overview } from "./destinations";
import { Painter } from "./painter";
import { COUNTRIES, placeOf } from "./places";

interface Props {
  overview: Overview;
  settings: Settings;
  onSettings: (settings: Settings) => void;
  /** Opens the connections to one country, or the ones without a known country. */
  onOpen: (group: string) => void;
}

export function GlobeView({ overview, settings, onSettings, onOpen }: Props) {
  const { destinations, unknown } = overview;
  const land = useRef<HTMLCanvasElement>(null);
  const lines = useRef<HTMLCanvasElement>(null);
  const labels = useRef<HTMLDivElement>(null);
  const painter = useRef<Painter>(null);
  const { home } = settings;

  useEffect(() => {
    if (!land.current || !lines.current || !labels.current) return;
    const box = labels.current;
    const created = new Painter(land.current, lines.current, (project) => {
      for (const label of box.children) {
        if (!(label instanceof HTMLElement)) continue;
        const place = placeOf(label.dataset.code ?? null);
        if (!place) continue;
        const { x, y, visible } = project(place);
        label.style.transform = `translate(${x}px, ${y}px)`;
        label.style.visibility = visible ? "visible" : "hidden";
      }
    });
    painter.current = created;
    const watcher = new ResizeObserver(() => created.resize(box.clientWidth, box.clientHeight));
    watcher.observe(box);
    return () => watcher.disconnect();
  }, []);

  useEffect(() => {
    const place = placeOf(home);
    if (place) painter.current?.lookAt(place);
  }, [home]);

  useEffect(() => {
    painter.current?.show({ home: placeOf(home), lines: destinations });
  }, [home, destinations]);

  return (
    <div className="globe">
      <canvas ref={land} />
      <canvas ref={lines} />
      <div className="labels" ref={labels}>
        {destinations.map(({ code, name, rows }) => (
          <button key={code} type="button" className="label" data-code={code} onClick={() => onOpen(code)}>
            {name} {rows.length}
          </button>
        ))}
      </div>
      <div className="corner">
        <label>
          Home{" "}
          <select
            value={home ?? ""}
            onChange={(event) => onSettings({ ...settings, home: event.target.value || null })}
          >
            <option value="">Choose your country</option>
            {COUNTRIES.map(({ code, name }) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <button type="button" onClick={() => onOpen("unknown")}>
          Unknown location: {unknown.length}
        </button>
      </div>
    </div>
  );
}
