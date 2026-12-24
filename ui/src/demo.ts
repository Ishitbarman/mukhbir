// Made-up connections, for screenshots. Nothing here comes from this computer, and nothing
// here can reach the real history: this file never talks to the Rust side.
import type { Source } from "./source";
import type {
  AlertRow,
  BlockedApp,
  BlockPreview,
  ConnectionRow,
  KnownApp,
  ListenerRow,
  RecordedProcess,
  Report,
  Settings,
} from "./types";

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

function demoAlerts(now: number): AlertRow[] {
  const alert = (id: number, kind: AlertRow["kind"], title: string, text: string, path: string): AlertRow => ({
    id,
    kind,
    title,
    text,
    path,
    appId: id,
    muted: false,
    created: now - id * 47 * 60_000,
  });
  return [
    alert(1, "newApp", "Tidepool Music.exe went online for the first time", "The publisher is Tidepool Streaming.", tidepool.path),
    alert(2, "newScript", "node.exe ran a new script: kite-shop", "Mukhbir hasn't seen this script online before.", "C:\\Demo\\kite-shop\\server.js"),
    alert(3, "signatureLost", "Pebble Notes.exe is no longer signed", "It was signed by Pebble Sync. Someone may have replaced the file.", pebble.path),
  ];
}

function demoKnown(now: number): KnownApp[] {
  const known = (id: number, { name, path, script }: App, publisher: string | null): KnownApp => ({
    id,
    name,
    path,
    signature: publisher ? "signed" : "unsigned",
    publisher,
    checkFailed: false,
    scripts: script ? [`${script.package ?? "garden.py"} (${script.path})`] : [],
    muted: false,
    baseline: id > 3,
    firstSeen: now,
  });
  return [
    known(1, tidepool, "Tidepool Streaming"),
    known(2, kite, "Example Foundation"),
    known(3, pebble, null),
    known(4, garden, "Example Foundation"),
    known(5, lantern, "Lantern Project"),
    known(6, paperboat, "Paperboat Hosting"),
  ];
}

/** It looks like a real rule, but Windows never hears about it. */
function demoPreview(name: string, path: string, number: number): BlockPreview {
  const id = number.toString(16).padStart(32, "0");
  return {
    id,
    app: name,
    rule: {
      name: `Mukhbir ${id}`,
      group: "Mukhbir",
      description: "Added by Mukhbir, because you chose to block this app.",
      program: path,
      direction: "Outgoing",
      action: "Block",
      profiles: "All networks",
      protocol: "Any",
      enabled: true,
      limits: "",
    },
    warnings: ["A connection that is already open may stay open until the app next uses it."],
    canChange: true,
  };
}

/** A made-up package whose install script contacts a server of its own. */
function demoReport(started: number, stopped: number): Report {
  const process = (depth: number, title: string, servers: number[]): RecordedProcess => ({
    parent: depth === 0 ? null : depth - 1,
    depth,
    title,
    path: `C:\\Demo\\${title}`,
    scriptPath: null,
    started,
    ended: stopped,
    parentDiffers: false,
    servers,
    onlyLookedUp: [],
  });
  const server = {
    domainSource: "dns",
    ports: [443],
    homeNetwork: false,
    note: null,
  };
  return {
    started,
    stopped,
    incomplete: [],
    summary: ["4 programs ran, and contacted 2 servers.", "1 server is new: Mukhbir had never seen it before."],
    servers: [
      {
        ...server,
        name: "stats.confetti.example",
        domain: "stats.confetti.example",
        ips: ["203.0.113.77"],
        owners: ["Example Cloud"],
        countries: ["Singapore"],
        isNew: true,
        note: "New site on a network you've used before (Example Cloud).",
        processes: [3],
      },
      {
        ...server,
        name: "packages.example",
        domain: "packages.example",
        ips: ["192.0.2.60"],
        owners: ["Sample Networks"],
        countries: ["Germany"],
        isNew: false,
        processes: [1],
      },
    ],
    processes: [
      process(0, "powershell.exe", []),
      process(1, "node: npm", [1]),
      process(2, "node: confetti", []),
      process(3, "node: report.js", [0]),
    ],
    unrelated: [{ title: lantern.title, path: lantern.path, servers: ["news.example"] }],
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

  let alerts = demoAlerts(begin);
  let known = demoKnown(begin);
  let rules = 1;
  let offered: BlockPreview | undefined;
  const block = ({ id, app, rule }: BlockPreview, since: number): BlockedApp => ({
    id,
    app,
    rule,
    since,
    failed: null,
    status: "Blocked.",
    isProblem: false,
  });
  let blocked = [block(demoPreview("Confetti Updater.exe", "C:\\Demo\\Confetti Updater.exe", rules), begin)];
  let recordingSince: number | null = null;
  let reports: { id: number; report: Report }[] = [];
  const findReport = (id: number) => reports.find((saved) => saved.id === id)?.report;
  const isBlocked = (path: string | null) => blocked.some(({ rule }) => rule.program === path);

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
      const open = all().filter((row) => row.ended === null && !isBlocked(row.appPath));
      const connections = open.map((row) => ({ ...row, started: null })).sort(byName);
      return Promise.resolve({ connections, listeners, hasLocations: true, historyProblem: null, alertCount: alerts.length, blockProblems: 0, alertsWanted: 0 });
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
      alerts = [];
      reports = [];
      known = known.map((app) => ({ ...app, baseline: true, muted: false, firstSeen: begin }));
      return Promise.resolve();
    },
    settings: () => Promise.resolve(settings),
    saveSettings: (next) => {
      settings = next;
      return Promise.resolve();
    },
    alerts: () => Promise.resolve({ alerts, known }),
    dismissAlerts: (id) => {
      alerts = alerts.filter((alert) => id !== null && alert.id !== id);
      return Promise.resolve();
    },
    muteApp: (appId, muted) => {
      alerts = alerts.map((alert) => (alert.appId === appId ? { ...alert, muted } : alert));
      known = known.map((app) => (app.id === appId ? { ...app, muted } : app));
      return Promise.resolve();
    },
    blockedApps: () => Promise.resolve({ apps: blocked, canChange: true }),
    previewBlock: (rowId) => {
      const row = all().find(({ id }) => id === rowId);
      if (!row?.appName || !row.appPath) return Promise.reject(new Error("that connection is gone"));
      if (isBlocked(row.appPath)) return Promise.reject(new Error("this program is already blocked"));
      rules += 1;
      offered = demoPreview(row.appName, row.appPath, rules);
      return Promise.resolve(offered);
    },
    blockApp: (id) => {
      if (offered?.id !== id) return Promise.reject(new Error("that rule isn't on screen any more"));
      blocked = [...blocked, block(offered, clock())];
      offered = undefined;
      return Promise.resolve();
    },
    unblockApp: (id) => {
      blocked = blocked.filter((app) => app.id !== id);
      return Promise.resolve();
    },
    recordingStatus: () =>
      Promise.resolve({
        state: recordingSince === null ? "idle" : "recording",
        since: recordingSince,
        hasEnded: false,
        problem: null,
      }),
    // No terminal opens, and nothing is recorded.
    startRecording: () => {
      recordingSince = clock();
      return Promise.resolve();
    },
    stopRecording: () => {
      const saved = { id: reports.length + 1, report: demoReport(recordingSince ?? clock(), clock()) };
      recordingSince = null;
      reports = [saved, ...reports];
      return Promise.resolve(saved);
    },
    recordings: () => Promise.resolve(reports.map(({ id, report: { started, stopped } }) => ({ id, started, stopped }))),
    recording: (id) => {
      const report = findReport(id);
      return report ? Promise.resolve(report) : Promise.reject(new Error("that report is gone"));
    },
    recordingText: (id) => {
      const report = findReport(id);
      return report
        ? Promise.resolve(["Mukhbir Install Watch report (demo)", ...report.summary].join("\n"))
        : Promise.reject(new Error("that report is gone"));
    },
    exportRecording: () => Promise.reject(new Error("the demo saves no files")),
    // Demo mode must not change what Windows does.
    startWithWindows: () => Promise.resolve(null),
    setStartWithWindows: () => Promise.resolve(),
  };
}
