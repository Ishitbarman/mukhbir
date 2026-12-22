// Decides what the globe shows. Every connection ends up in exactly one place here.
import type { ConnectionRow } from "../types";
import { placeOf } from "./places";
import type { Place } from "./places";

/** All connections to one country. They share one line. No rows means that the last one just closed. */
export interface Destination {
  code: string;
  name: string;
  place: Place;
  rows: ConnectionRow[];
}

export interface Overview {
  /** The busiest country first. */
  destinations: Destination[];
  /** We don't know the country, or it isn't on the map. Never drawn. */
  unknown: ConnectionRow[];
  /** Other devices at home, such as a printer. */
  homeNetwork: ConnectionRow[];
}

/** `justClosed` keeps a line around for a moment, so that short connections can be seen too. */
export function overview(rows: ConnectionRow[], justClosed: ConnectionRow[] = []): Overview {
  const found = new Map<string, Destination>();
  const unknown: ConnectionRow[] = [];
  const homeNetwork: ConnectionRow[] = [];
  for (const row of rows) {
    const code = row.countryCode;
    const place = placeOf(code);
    if (row.homeNetwork) homeNetwork.push(row);
    else if (code === null || !place) unknown.push(row);
    else {
      const known = found.get(code);
      if (known) known.rows.push(row);
      else found.set(code, { code, name: row.country ?? code, place, rows: [row] });
    }
  }
  for (const { countryCode: code, country, homeNetwork } of justClosed) {
    const place = placeOf(code);
    if (homeNetwork || code === null || !place || found.has(code)) continue;
    found.set(code, { code, name: country ?? code, place, rows: [] });
  }
  const destinations = [...found.values()].sort(
    (a, b) => b.rows.length - a.rows.length || a.name.localeCompare(b.name),
  );
  return { destinations, unknown, homeNetwork };
}
