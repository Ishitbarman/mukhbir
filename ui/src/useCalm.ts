import { useSyncExternalStore } from "react";

const question = () => window.matchMedia("(prefers-reduced-motion: reduce)");

function subscribe(onChange: () => void) {
  const answer = question();
  answer.addEventListener("change", onChange);
  return () => answer.removeEventListener("change", onChange);
}

/** Whether Windows is set to show fewer animations. */
export function useSystemCalm(): boolean {
  return useSyncExternalStore(subscribe, () => question().matches);
}
