import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { LiveView } from "./types";

const REFRESH_MS = 1000;

export type Live =
  | { status: "loading" }
  | { status: "ready"; view: LiveView }
  | { status: "failed"; message: string };

/** Asks the Rust side what is open, once a second. */
export function useLiveView(): Live {
  const [live, setLive] = useState<Live>({ status: "loading" });

  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    async function refresh() {
      let next: Live;
      try {
        // null means that the first look hasn't finished yet.
        const view = await invoke<LiveView | null>("live_view");
        next = view ? { status: "ready", view } : { status: "loading" };
      } catch (error) {
        // Old rows would look current, so a failure replaces them.
        next = { status: "failed", message: String(error) };
      }
      if (stopped) return;
      setLive(next);
      // Waits for each answer before asking again, so slow answers can't pile up.
      timer = setTimeout(() => void refresh(), REFRESH_MS);
    }

    void refresh();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);

  return live;
}
