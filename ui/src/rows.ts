// Searching, sorting and wording for connections.
import type { ConnectionRow, TcpState } from "./types";

const STATES: Record<TcpState, string> = {
  listen: "Listening",
  synSent: "Connecting",
  synReceived: "Connecting",
  established: "Connected",
  finWait1: "Closing",
  finWait2: "Closing",
  closeWait: "Closing",
  closing: "Closing",
  lastAck: "Closing",
  timeWait: "Closed",
  closed: "Closed",
  unknown: "Unknown",
};

export const stateLabel = (state: TcpState) => STATES[state];

export const timeLabel = (time: number) =>
  new Date(time).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "medium" });

export function countryLabel(row: ConnectionRow): string {
  return row.homeNetwork ? "Your network" : (row.country ?? "Unknown");
}

/** What the country filter compares. */
export function placeLabel(row: ConnectionRow): string {
  return row.homeNetwork ? "Your network" : (row.country ?? "Unknown location");
}

/** Each country once, from A to Z. The chosen one stays, even when its last connection has closed. */
export function countries(rows: ConnectionRow[], chosen: string): string[] {
  const names = new Set(rows.map((row) => row.country ?? "").concat(chosen));
  names.delete("");
  return [...names].sort(natural.compare);
}

export function matches(row: ConnectionRow, search: string): boolean {
  const text = [
    row.title,
    row.appName,
    row.appPath,
    row.scriptPath,
    row.scriptPackage,
    ...row.services,
    row.pid,
    row.remoteIp,
    row.remotePort,
    row.domain,
    countryLabel(row),
    row.owner,
  ];
  return text.join("\n").toLowerCase().includes(search.trim().toLowerCase());
}

export type SortKey = "title" | "pid" | "remoteIp" | "remotePort" | "country" | "owner" | "state" | "started";
export interface Sort {
  key: SortKey;
  descending: boolean;
}

const natural = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

function sortValue(row: ConnectionRow, key: SortKey): string {
  if (key === "country") return countryLabel(row);
  if (key === "state") return row.state ? stateLabel(row.state) : "";
  return String(row[key] ?? "");
}

/** Rows that compare equal keep their order, so the list doesn't jump around. */
export function sorted(rows: ConnectionRow[], { key, descending }: Sort): ConnectionRow[] {
  const direction = descending ? -1 : 1;
  return [...rows].sort((a, b) => direction * natural.compare(sortValue(a, key), sortValue(b, key)));
}

export interface Group {
  key: string;
  title: string;
  rows: ConnectionRow[];
}

/** One group per app. Two programs with the same name but different places stay apart. */
export function grouped(rows: ConnectionRow[]): Group[] {
  const groups = new Map<string, Group>();
  for (const row of rows) {
    const key = JSON.stringify([row.title, row.appPath, row.scriptPath]);
    const group = groups.get(key) ?? { key, title: row.title, rows: [] };
    group.rows.push(row);
    groups.set(key, group);
  }
  return [...groups.values()];
}

export const count = (amount: number, word: string) => `${amount} ${word}${amount === 1 ? "" : "s"}`;
