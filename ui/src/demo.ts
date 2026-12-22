// Made-up connections, for screenshots. Nothing here comes from this computer, and nothing
// here can reach the real history: this file never talks to the Rust side.
import type { Source } from "./source";
import type { ConnectionRow, ListenerRow, Settings } from "./types";

interface Script {
  path: string;
  package: string | null;
}
interface App {
  title: string;
  name: string;
  path: string;
  pid: number;
  script?: Script;
}

const app = (name: string, pid: number): App => ({ title: name, name, path: `C:\\Demo\\${name}`, pid });
const kite: App = {
  ...app("node.exe", 4210),
  title: "node: kite-shop",
  script: { path: "C:\\Demo\\kite-shop\\server.js", package: "kite-shop" },
};
const garden: App = { ...app("python.exe", 4388), title: "python: garden.py", script: { path: "C:\\Demo\\garden.py", package: null } };
const lantern = app("Lantern Browser.exe", 2040);
const paperboat = app("Paperboat Mail.exe", 3312);
const tidepool = app("Tidepool Music.exe", 5120);
const pebble = app("Pebble Notes.exe", 2876);

interface Demo {
  app: App;
  /** null is a location we don't know. */
  code: string | null;
  owner: string;
  /** Opens again after this many seconds. Without it, the connection stays open. */
  every?: number;
  /** For how many seconds it stays open each time. */
  open?: number;
}

const DEMOS: Demo[] = [
  ...Array.from({ length: 9 }, (): Demo => ({ app: lantern, code: "US", owner: "Example Cloud" })),
  { app: lantern, code: "US", owner: "Example Cloud", every: 9, open: 5 },
  ...Array.from({ length: 4 }, (): Demo => ({ app: lantern, code: "DE", owner: "Sample Networks" })),
  { app: paperboat, code: "CH", owner: "Paperboat Hosting" },
  { app: paperboat, code: "CH", owner: "Paperboat Hosting", every: 14, open: 6 },
  { app: tidepool, code: "SE", owner: "Tidepool Streaming" },
  { app: tidepool, code: "SE", owner: "Tidepool Streaming" },
  { app: tidepool, code: "BR", owner: "Sample Networks" },
  { app: pebble, code: "JP", owner: "Pebble Sync" },
  { app: pebble, code: "JP", owner: "Pebble Sync", every: 11, open: 4 },
  { app: kite, code: "SG", owner: "Example Cloud" },
  { app: kite, code: "IN", owner: "Example Cloud", every: 17, open: 8 },
  { app: kite, code: "CA", owner: "Sample Networks" },
  { app: garden, code: "KE", owner: "Garden Weather" },
  { app: garden, code: "ZA", owner: "Garden Weather", every: 13, open: 3 },
  { app: garden, code: "AU", owner: "Garden Weather", every: 21, open: 9 },
  { app: lantern, code: null, owner: "Example Networks" },
  { app: pebble, code: null, owner: "Example Networks", every: 19, open: 7 },
];

/** Made up too, so that a screenshot doesn't show where you live. */
const HOME = "PT";
const NAMES = new Intl.DisplayNames(["en"], { type: "region" });
/** The history starts this long ago, so that it isn't empty. */
const HEAD_START_MS = 120_000;
const PAGE = 200;

function toRow({ app, code, owner }: Demo, index: number): ConnectionRow {
  // Addresses that are reserved for documentation.
  const networks = ["192.0.2.", "198.51.100.", "203.0.113."];
  return {
    id: `demo ${index}`,
    title: app.title,
    appName: app.name,
    appPath: app.path,
    pid: app.pid,
    services: [],
    scriptStatus: app.script ? "identified" : "notAHost",
    scriptPath: app.script?.path ?? null,
    scriptPackage: app.script?.package ?? null,
    remoteIp: `${networks[index % 3]}${10 + index}`,
    remotePort: 443,
    homeNetwork: false,
    countryCode: code,
    country: code && (NAMES.of(code) ?? code),
    owner,
    asn: 64496 + (owner.length % 16),
    domain: null,
    domainSource: null,
    state: "established",
    started: null,
    ended: null,
  };
}

/** Every time a demo connection was open between two moments, in seconds. */
function visits({ every, open = 0 }: Demo, index: number, from: number, to: number) {
  if (every === undefined) return [{ round: 0, start: from, end: Infinity }];
  const first = Math.ceil((from - index) / every);
  const last = Math.floor((to - index) / every);
  return Array.from({ length: Math.max(0, last - first + 1) }, (_, step) => {
    const start = (first + step) * every + index;
    return { round: first + step, start, end: start + open };
  });
}

export function createDemo(clock: () => number = Date.now): Source {
  let begin = clock() - HEAD_START_MS;
  let settings: Settings = { home: HOME, flatMap: false, reduceMotion: null };

  const all = () => {
    const now = clock();
    return DEMOS.flatMap((demo, index) =>
      visits(demo, index, 0, (now - begin) / 1000).map(({ round, start, end }) => {
        const row = toRow(demo, index);
        const ended = begin + end * 1000;
        return { ...row, id: `${row.id} ${round}`, started: begin + start * 1000, ended: ended <= now ? ended : null };
      }),
    );
  };
  const byName = (a: { title: string }, b: { title: string }) => a.title.localeCompare(b.title);
  const listeners = [lantern, pebble, tidepool].map(
    ({ title, path, pid }, index): ListenerRow => ({ id: `demo udp ${index}`, title, appPath: path, pid, port: 50000 + index }),
  );

  return {
    live: () => {
      const open = all().filter((row) => row.ended === null);
      const connections = open.map((row) => ({ ...row, started: null })).sort(byName);
      return Promise.resolve({ connections, listeners, hasLocations: true, historyProblem: null });
    },
    history: (text) => {
      const wanted = text.trim().toLowerCase();
      const rows = all()
        .map((row) => ({ ...row, state: null }))
        .filter((row) => [row.title, row.country, row.owner, row.remoteIp].join("\n").toLowerCase().includes(wanted))
        .sort((a, b) => b.started - a.started);
      return Promise.resolve({ rows: rows.slice(0, PAGE), more: rows.length > PAGE });
    },
    deleteEverything: () => {
      begin = clock();
      return Promise.resolve();
    },
    settings: () => Promise.resolve(settings),
    saveSettings: (next) => {
      settings = next;
      return Promise.resolve();
    },
  };
}
