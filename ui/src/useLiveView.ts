import { useEffect, useState } from "react";
import { LINE_STAYS_MS } from "./globe/look";
import type { Source } from "./source";
import type { ConnectionRow, LiveView } from "./types";

const REFRESH_MS = 1000;

export type Live =
  | { status: "loading" }
  | { status: "ready"; view: LiveView; justClosed: ConnectionRow[] }
  | { status: "failed"; message: string };

/** Asks what is open, once a second. */
export function useLiveView(source: Source): Live {
  const [live, setLive] = useState<Live>({ status: "loading" });

  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // When each connection was last seen, for those that were open a moment ago.
    const recent = new Map<string, { row: ConnectionRow; seen: number }>();

    async function refresh() {
      let next: Live;
      try {
        const view = await source.live();
        next = view ? { status: "ready", view, justClosed: closed(view.connections) } : { status: "loading" };
      } catch (error) {
        // Old rows would look current, so a failure replaces them.
        next = { status: "failed", message: String(error) };
      }
      if (stopped) return;
      setLive(next);
      // Waits for each answer before asking again, so slow answers can't pile up.
      timer = setTimeout(() => void refresh(), REFRESH_MS);
    }

    function closed(open: ConnectionRow[]): ConnectionRow[] {
      const now = Date.now();
      for (const [id, { seen }] of recent) if (now - seen > LINE_STAYS_MS + REFRESH_MS) recent.delete(id);
      for (const row of open) recent.set(row.id, { row, seen: now });
      return [...recent.values()].filter(({ seen }) => seen < now).map(({ row }) => row);
    }

    void refresh();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [source]);

  return live;
}
