import { Fragment, useState } from "react";
import { count, countryLabel, grouped, sorted, stateLabel, timeLabel } from "./rows";
import type { Sort, SortKey } from "./rows";
import type { ConnectionRow } from "./types";

interface Column {
  key: SortKey;
  heading: string;
  isNumber?: boolean;
}

const SHARED: Column[] = [
  { key: "title", heading: "App" },
  { key: "pid", heading: "Process ID", isNumber: true },
  { key: "remoteIp", heading: "IP address" },
  { key: "remotePort", heading: "Port", isNumber: true },
  { key: "country", heading: "Country" },
  { key: "owner", heading: "Network owner" },
];
const LIVE: Column[] = [...SHARED, { key: "state", heading: "State" }];
const HISTORY: Column[] = [...SHARED, { key: "started", heading: "Started" }];

interface Props {
  rows: ConnectionRow[];
  kind: "live" | "history";
  groupByApp: boolean;
  selectedId: string | undefined;
  onSelect: (row: ConnectionRow) => void;
}

export function ConnectionTable({ rows, kind, groupByApp, selectedId, onSelect }: Props) {
  const isLive = kind === "live";
  const [sort, setSort] = useState<Sort>(
    isLive ? { key: "title", descending: false } : { key: "started", descending: true },
  );
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const columns = isLive ? LIVE : HISTORY;
  const ordered = sorted(rows, sort);

  const sortBy = (key: SortKey) =>
    setSort((old) => ({ key, descending: old.key === key && !old.descending }));

  const toggle = (key: string) => {
    const next = new Set(opened);
    if (!next.delete(key)) next.add(key);
    setOpened(next);
  };

  const line = (row: ConnectionRow) => (
    <tr key={row.id} className={row.id === selectedId ? "selected" : undefined} onClick={() => onSelect(row)}>
      <td className="app" title={row.title}>
        <button type="button" className="plain">
          {row.title}
        </button>
      </td>
      <td className="number">{row.pid}</td>
      <td className="address">{row.remoteIp}</td>
      <td className="number">{row.remotePort}</td>
      <td>{countryLabel(row)}</td>
      <td className="owner" title={row.owner ?? undefined}>
        {row.owner ?? (row.homeNetwork ? "" : "Unknown")}
      </td>
      {isLive ? <td>{row.state && stateLabel(row.state)}</td> : <td>{row.started && timeLabel(row.started)}</td>}
    </tr>
  );

  return (
    <table>
      <thead>
        <tr>
          {columns.map(({ key, heading, isNumber }) => {
            const direction = sort.descending ? "descending" : "ascending";
            return (
              <th
                key={key}
                scope="col"
                className={isNumber ? "number" : undefined}
                aria-sort={sort.key === key ? direction : undefined}
              >
                <button type="button" className="plain" onClick={() => sortBy(key)}>
                  {heading}
                </button>
              </th>
            );
          })}
        </tr>
      </thead>
      <tbody>
        {groupByApp
          ? grouped(ordered).map(({ key, title, rows: members }) => (
              <Fragment key={key}>
                <tr className="group" onClick={() => toggle(key)}>
                  <td colSpan={columns.length}>
                    <button type="button" className="plain" aria-expanded={opened.has(key)}>
                      {title}
                    </button>{" "}
                    <span className="muted">{count(members.length, "connection")}</span>
                  </td>
                </tr>
                {opened.has(key) && members.map(line)}
              </Fragment>
            ))
          : ordered.map(line)}
      </tbody>
    </table>
  );
}
