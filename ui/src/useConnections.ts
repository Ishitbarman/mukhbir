import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { ConnectionRow } from "./types";

const REFRESH_MS = 1000;

export type Connections =
  | { status: "loading" }
  | { status: "ready"; rows: ConnectionRow[] }
  | { status: "failed"; message: string };

/** Asks the Rust side for the current connections once a second. */
export function useConnections(): Connections {
  const [connections, setConnections] = useState<Connections>({ status: "loading" });

  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    async function refresh() {
      let next: Connections;
      try {
        next = { status: "ready", rows: await invoke<ConnectionRow[]>("list_connections") };
      } catch (error) {
        // Old rows would look current, so a failure replaces them.
        next = { status: "failed", message: String(error) };
      }
      if (stopped) return;
      setConnections(next);
      // Waits for each answer before asking again, so slow answers can't pile up.
      timer = setTimeout(() => void refresh(), REFRESH_MS);
    }

    void refresh();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);

  return connections;
}
