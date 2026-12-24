import { useEffect, useMemo, useState } from "react";
import { version } from "../../package.json";
import { AlertsView } from "./AlertsView";
import { BlockedView } from "./BlockedView";
import { ConnectionTable } from "./ConnectionTable";
import { Details } from "./Details";
import { createDemo } from "./demo";
import { GlobeView, HOME_NETWORK, UNKNOWN } from "./globe/GlobeView";
import { GroupPanel } from "./globe/GroupPanel";
import { overview } from "./globe/destinations";
import type { Overview } from "./globe/destinations";
import { COUNTRIES, countryName } from "./globe/places";
import { HistoryView } from "./HistoryView";
import { RecordView } from "./RecordView";
import { UdpTable } from "./UdpTable";
import { count, countries, grouped, matches, placeLabel } from "./rows";
import { realSource } from "./source";
import type { Source } from "./source";
import type { ConnectionRow, LiveView, Settings } from "./types";
import { useSystemCalm } from "./useCalm";
import { useLiveView } from "./useLiveView";

const TABS = { globe: "Globe", live: "Live", history: "History", udp: "UDP", record: "Install Watch", alerts: "Alerts", blocked: "Blocked" } as const;
type Tab = keyof typeof TABS;
const PLACEHOLDERS: Partial<Record<Tab, string>> = { alerts: "Search alerts and apps", blocked: "Search blocked apps" };

const NOTHING_CHOSEN: Settings = { home: null, flatMap: false, reduceMotion: null };

/** Shows real data, or made-up data. The key makes sure that nothing on screen survives the switch. */
export function App() {
  const [demo, setDemo] = useState<Source>();
  const onDemo = () => setDemo(demo ? undefined : createDemo());
  return demo ? (
    <Workspace key="demo" source={demo} isDemo onDemo={onDemo} />
  ) : (
    <Workspace key="real" source={realSource} isDemo={false} onDemo={onDemo} />
  );
}

interface WorkspaceProps {
  source: Source;
  isDemo: boolean;
  /** Turns demo mode on or off. */
  onDemo: () => void;
}

function Workspace({ source, isDemo, onDemo }: WorkspaceProps) {
  const live = useLiveView(source);
  const { settings, change, problem, forget } = useSettings(source);
  const systemCalm = useSystemCalm();
  const calm = settings?.reduceMotion ?? systemCalm;
  const [tab, setTab] = useState<Tab>("globe");
  const [search, setSearch] = useState("");
  const [groupByApp, setGroupByApp] = useState(false);
  const [hideHomeNetwork, setHideHomeNetwork] = useState(false);
  const [country, setCountry] = useState(""); // Empty means all countries.
  const [selected, setSelected] = useState<ConnectionRow>();
  const [group, setGroup] = useState<string>(); // What was picked on the globe.

  const view = live.status === "ready" ? live.view : undefined;
  const connections = view?.connections;
  const justClosed = live.status === "ready" ? live.justClosed : undefined;
  const places = useMemo(() => overview(connections ?? [], justClosed), [connections, justClosed]);
  const rows = (view?.connections ?? []).filter(
    (row) =>
      matches(row, search) && !(hideHomeNetwork && row.homeNetwork) && (country === "" || placeLabel(row) === country),
  );
  // While a live connection is open, its details keep up with it, and stay once it closes.
  const showsLive = tab === "live" || tab === "globe";
  const showsNow = showsLive || tab === "udp";
  const current = showsLive ? view?.connections.find((row) => row.id === selected?.id) : undefined;
  const latest = selected && current ? newest(selected, current) : selected;
  if (latest !== selected) setSelected(latest);
  const goTo = (next: Tab) => {
    // The globe and the list show the same connections, so the details stay open between them.
    if (!showsLive || (next !== "live" && next !== "globe")) setSelected(undefined);
    setGroup(undefined);
    setTab(next);
  };
  const openGroup = (key: string) => {
    const members = groupRows(places, key);
    setGroup(key);
    setSelected(members.length === 1 ? members[0] : undefined);
  };
  const showInList = (key: string) => {
    setSearch("");
    setCountry(placeLabel(groupRows(places, key)[0]));
    setHideHomeNetwork(false);
    goTo("live");
  };
  const showBlocked = () => {
    setSearch(""); // It was about connections, and could hide the app.
    goTo("blocked");
  };
  // Someone clicked a notification.
  const wanted = view?.alertsWanted ?? 0;
  const [answered, setAnswered] = useState(0);
  if (wanted > answered) {
    setAnswered(wanted);
    goTo("alerts");
  }
  const table = { groupByApp, selectedId: selected?.id, onSelect: setSelected };

  return (
    <>
      <header>
        <h1>Mukhbir</h1>
        {isDemo && <span className="demo">Demo</span>}
        <nav>
          {Object.entries(TABS).map(([key, name]) => (
            <button
              key={key}
              type="button"
              aria-current={tab === key ? "page" : undefined}
              onClick={() => goTo(key as Tab)}
            >
              {name}
              {key === "alerts" && !!view?.alertCount && <span className="badge">{view.alertCount}</span>}
              {key === "blocked" && !!view?.blockProblems && <span className="badge">{view.blockProblems}</span>}
            </button>
          ))}
        </nav>
        {view && <p>{summary(view)}</p>}
        <button type="button" className="quiet" aria-pressed={isDemo} onClick={onDemo}>
          {isDemo ? "Leave demo" : "Demo"}
        </button>
      </header>
      <div className="bar">
        {tab === "globe" ? (
          <>
            <label>
              Home{" "}
              <select
                value={settings?.home ?? ""}
                disabled={!settings}
                onChange={(event) => change({ home: event.target.value || null })}
              >
                <option value="">Choose your country</option>
                {COUNTRIES.map(({ code, name }) => (
                  <option key={code} value={code}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            <Checkbox
              label="Flat map"
              checked={settings?.flatMap ?? false}
              disabled={!settings}
              onChange={(flatMap) => change({ flatMap })}
            />
            <Checkbox
              label="Reduce motion"
              checked={calm}
              disabled={!settings}
              onChange={(reduceMotion) => change({ reduceMotion })}
            />
          </>
        ) : tab === "record" ? null : (
          <input
            type="search"
            aria-label="Search"
            placeholder={PLACEHOLDERS[tab] ?? "Search apps, addresses, countries and owners"}
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        )}
        {(tab === "live" || tab === "history") && (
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
      {problem && (
        <p className="warning" role="alert">
          Your choices here won't be remembered: {problem}.
        </p>
      )}
      <div className="content">
        <main>
          {tab === "history" && (
            <HistoryView
              source={source}
              {...table}
              search={search}
              hideHomeNetwork={hideHomeNetwork}
              onShowBlocked={showBlocked}
              onDeleted={() => {
                setSelected(undefined);
                forget();
              }}
            />
          )}
          {tab === "alerts" && <AlertsView source={source} search={search} latest={view} />}
          {tab === "blocked" && <BlockedView source={source} search={search} latest={view} />}
          {tab === "record" && <RecordView source={source} latest={view} />}
          {showsNow && live.status === "loading" && <p className="notice">Reading connections…</p>}
          {showsNow && live.status === "failed" && (
            <p className="notice" role="alert">
              Couldn't read connections: {live.message}. Trying again every second.
            </p>
          )}
          {tab === "globe" && view && settings && (
            <GlobeView
              overview={places}
              home={settings.home}
              flat={settings.flatMap}
              calm={calm}
              isDemo={isDemo}
              onOpen={openGroup}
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
            source={source}
            row={selected}
            hasClosed={showsLive && view !== undefined && !current}
            onShowBlocked={showBlocked}
            onClose={() => setSelected(undefined)}
          />
        )}
        {!selected && group && (
          <GroupPanel
            title={groupTitle(group)}
            rows={groupRows(places, group)}
            onSelect={setSelected}
            onShowInList={() => showInList(group)}
            onClose={() => setGroup(undefined)}
          />
        )}
      </div>
      <footer>
        Connections shorter than a second can be missed. Locations are approximate. IP geolocation by DB-IP.com
        (CC BY 4.0). Mukhbir {version} never looks for updates by itself. New versions are at
        github.com/Ishitbarman/mukhbir/releases.
      </footer>
    </>
  );
}

/** What the user chose. It works even when it can't be saved. */
function useSettings(source: Source) {
  const [settings, setSettings] = useState<Settings>();
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    let stopped = false;
    source.settings().then(
      (saved) => !stopped && setSettings(saved),
      (error: unknown) => {
        if (stopped) return;
        setSettings(NOTHING_CHOSEN);
        setProblem(String(error));
      },
    );
    return () => {
      stopped = true;
    };
  }, [source]);

  const change = (choice: Partial<Settings>) => {
    const next = { ...(settings ?? NOTHING_CHOSEN), ...choice };
    setSettings(next);
    source.saveSettings(next).then(
      () => setProblem(undefined),
      (error: unknown) => setProblem(String(error)),
    );
  };
  /** "Delete everything" has cleared the saved ones too. */
  const forget = () => setSettings(NOTHING_CHOSEN);
  return { settings, change, problem, forget };
}

function groupRows({ destinations, unknown, homeNetwork }: Overview, key: string): ConnectionRow[] {
  if (key === UNKNOWN) return unknown;
  if (key === HOME_NETWORK) return homeNetwork;
  return destinations.find(({ code }) => code === key)?.rows ?? [];
}

function groupTitle(key: string): string {
  if (key === UNKNOWN) return "Unknown location";
  return key === HOME_NETWORK ? "Your network" : countryName(key);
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
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}

function Checkbox({ label, checked, disabled, onChange }: CheckboxProps) {
  return (
    <label>
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />{" "}
      {label}
    </label>
  );
}

function summary({ connections }: LiveView): string {
  return `${count(grouped(connections).length, "app")} online, ${count(connections.length, "connection")}`;
}
