import { useEffect, useMemo, useState } from "react";
import { ConnectionTable } from "./ConnectionTable";
import { Details } from "./Details";
import { GlobeView } from "./globe/GlobeView";
import { overview } from "./globe/destinations";
import { HistoryView } from "./HistoryView";
import { UdpTable } from "./UdpTable";
import { count, countries, grouped, matches } from "./rows";
import { realSource } from "./source";
import type { ConnectionRow, LiveView, Settings } from "./types";
import { useLiveView } from "./useLiveView";

const TABS = { globe: "Globe", live: "Live", history: "History", udp: "UDP" } as const;
type Tab = keyof typeof TABS;

export function App() {
  const source = realSource;
  const live = useLiveView(source);
  const [settings, setSettings] = useState<Settings>({ home: null, flatMap: false, reduceMotion: null });
  useEffect(() => void source.settings().then(setSettings, () => undefined), [source]);
  const [tab, setTab] = useState<Tab>("globe");
  const [search, setSearch] = useState("");
  const [groupByApp, setGroupByApp] = useState(false);
  const [hideHomeNetwork, setHideHomeNetwork] = useState(false);
  const [country, setCountry] = useState(""); // Empty means all countries.
  const [selected, setSelected] = useState<ConnectionRow>();

  const view = live.status === "ready" ? live.view : undefined;
  const connections = view?.connections;
  const places = useMemo(() => overview(connections ?? []), [connections]);
  const rows = (view?.connections ?? []).filter(
    (row) =>
      matches(row, search) && !(hideHomeNetwork && row.homeNetwork) && (country === "" || row.country === country),
  );
  // While a live connection is open, its details keep up with it, and stay once it closes.
  const current = tab === "live" ? view?.connections.find((row) => row.id === selected?.id) : undefined;
  const latest = selected && current ? newest(selected, current) : selected;
  if (latest !== selected) setSelected(latest);
  const table = { groupByApp, selectedId: selected?.id, onSelect: setSelected };

  return (
    <>
      <header>
        <h1>Mukhbir</h1>
        <nav>
          {Object.entries(TABS).map(([key, name]) => (
            <button
              key={key}
              type="button"
              aria-current={tab === key ? "page" : undefined}
              onClick={() => {
                setTab(key as Tab);
                setSelected(undefined);
              }}
            >
              {name}
            </button>
          ))}
        </nav>
        {view && <p>{summary(view)}</p>}
      </header>
      <div className="bar">
        <input
          type="search"
          aria-label="Search"
          placeholder="Search apps, addresses, countries and owners"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        {tab !== "udp" && (
          <>
            <Checkbox label="Group by app" checked={groupByApp} onChange={setGroupByApp} />
            <Checkbox label="Hide my own network" checked={hideHomeNetwork} onChange={setHideHomeNetwork} />
          </>
        )}
        {tab === "live" && (
          <select aria-label="Country" value={country} onChange={(event) => setCountry(event.target.value)}>
            <option value="">All countries</option>
            {countries(view?.connections ?? [], country).map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
        )}
      </div>
      {view?.historyProblem && (
        <p className="warning" role="alert">
          History isn't being saved: {view.historyProblem}.
        </p>
      )}
      {view && !view.hasLocations && (
        <p className="warning">Countries and network owners are missing, because the location files weren't found.</p>
      )}
      <div className="content">
        <main>
          {tab === "history" && (
            <HistoryView
              source={source}
              {...table}
              search={search}
              hideHomeNetwork={hideHomeNetwork}
              onDeleted={() => setSelected(undefined)}
            />
          )}
          {tab !== "history" && live.status === "loading" && <p className="notice">Reading connections…</p>}
          {tab !== "history" && live.status === "failed" && (
            <p className="notice" role="alert">
              Couldn't read connections: {live.message}. Trying again every second.
            </p>
          )}
          {tab === "globe" && view && (
            <GlobeView
              overview={places}
              settings={settings}
              onSettings={(next) => {
                setSettings(next);
                void source.saveSettings(next);
              }}
              onOpen={() => setTab("live")}
            />
          )}
          {tab === "udp" && view && <UdpTable rows={view.listeners} search={search} />}
          {tab === "live" && view && rows.length > 0 && <ConnectionTable {...table} rows={rows} kind="live" />}
          {tab === "live" && view && rows.length === 0 && (
            <p className="notice">
              {view.connections.length === 0
                ? "No app has an open TCP connection right now."
                : "No open connection matches."}
            </p>
          )}
        </main>
        {selected && (
          <Details
            row={selected}
            hasClosed={tab === "live" && view !== undefined && !current}
            onClose={() => setSelected(undefined)}
          />
        )}
      </div>
      <footer>
        Connections shorter than a second can be missed. Locations are approximate. IP geolocation by DB-IP.com
        (CC BY 4.0).
      </footer>
    </>
  );
}

/** Returns `old` itself when nothing has changed. */
function newest(old: ConnectionRow, current: ConnectionRow): ConnectionRow {
  // When an app closes first, only the state is news. What we knew about the app is still true.
  const next = old.appName !== null && current.appName === null ? { ...old, state: current.state } : current;
  return JSON.stringify(next) === JSON.stringify(old) ? old : next;
}

interface CheckboxProps {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

function Checkbox({ label, checked, onChange }: CheckboxProps) {
  return (
    <label>
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} /> {label}
    </label>
  );
}

function summary({ connections }: LiveView): string {
  return `${count(grouped(connections).length, "app")} online, ${count(connections.length, "connection")}`;
}
