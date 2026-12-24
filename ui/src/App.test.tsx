import { invoke } from "@tauri-apps/api/core";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { LINE_STAYS_MS } from "./globe/look";
import { row } from "./testing";
import type { Report, RecordingStatus, Alerts, BlockedApp, BlockPreview, FirewallRule, ConnectionRow, HistoryPage, LiveView, Settings } from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const other = row({ id: "2", title: "other.exe", appName: "other.exe", appPath: "C:\\other.exe", remotePort: 80 });

function view(connections: ConnectionRow[], changes: Partial<LiveView> = {}): LiveView {
  return { connections, listeners: [], hasLocations: true, historyProblem: null, alertCount: 0, blockProblems: 0, alertsWanted: 0, ...changes };
}

// What the Rust side answers. Tests change these.
const live = vi.fn<() => Promise<LiveView | null>>();
const history = vi.fn<(text: string, hideHomeNetwork: boolean) => Promise<HistoryPage>>();
const deleteEverything = vi.fn<() => Promise<null>>();
const settings = vi.fn<() => Promise<Settings>>();
const saveSettings = vi.fn<(settings: Settings) => Promise<null>>();

const alerts = vi.fn<() => Promise<Alerts>>();
let blocked: BlockedApp[] = [];
let canChange = true;
const blockedApps = vi.fn<() => Promise<{ apps: BlockedApp[]; canChange: boolean }>>();
let recording: RecordingStatus;
let saved: { id: number; started: number; stopped: number }[] = [];
/** Every other command, with what was sent along. */
const sent = vi.fn<(command: string, args: unknown) => Promise<unknown>>();

/** Lets time pass, and lets React show whatever changed. */
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
const type = (text: string) => fireEvent.change(screen.getByRole("searchbox"), { target: { value: text } });
const cells = (line: HTMLElement) =>
  within(line)
    .getAllByRole("cell")
    .map((cell) => cell.textContent);
const apps = () =>
  screen
    .getAllByRole("row")
    .slice(1)
    .map((line) => cells(line)[0]);

async function openGlobe() {
  render(<App />);
  await wait(0);
}

async function open() {
  await openGlobe();
  click("Live");
}

async function openHistory() {
  await open();
  click("History");
  await wait(200);
}

beforeEach(() => {
  vi.useFakeTimers();
  live.mockReset().mockResolvedValue(view([row()]));
  history.mockReset().mockResolvedValue({ rows: [], more: false });
  deleteEverything.mockReset().mockResolvedValue(null);
  settings.mockReset().mockResolvedValue({ home: null, flatMap: false, reduceMotion: null });
  saveSettings.mockReset().mockResolvedValue(null);
  alerts.mockReset().mockResolvedValue({ alerts: [], known: [] });
  sent.mockReset().mockResolvedValue(null);
  blocked = [];
  canChange = true;
  recording = { state: "idle", since: null, hasEnded: false, problem: null };
  saved = [];
  blockedApps.mockReset().mockImplementation(() => Promise.resolve({ apps: blocked, canChange }));
  // The test browser has no canvas, and never scrolls or changes size.
  Element.prototype.scrollIntoView = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === "live_view") return live();
    if (command === "search_history") {
      const { text, hideHomeNetwork } = args as { text: string; hideHomeNetwork: boolean };
      return history(text, hideHomeNetwork);
    }
    if (command === "delete_everything") return deleteEverything();
    if (command === "settings") return settings();
    if (command === "save_settings") return saveSettings((args as { settings: Settings }).settings);
    if (command === "alerts") return alerts();
    if (command === "blocked_apps") return blockedApps();
    if (command === "recording_status") return Promise.resolve(recording);
    if (command === "recordings") return Promise.resolve(saved);
    if (["start_recording", "stop_recording", "recording", "recording_text", "export_recording"].includes(command)) {
      return sent(command, args);
    }
    if (["block_app", "unblock_app", "preview_block", "dismiss_alerts", "mute_app", "start_with_windows", "set_start_with_windows"].includes(command)) {
      return sent(command, args);
    }
    throw new Error(`unknown command ${command}`);
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const germany = (id: string, changes: Partial<ConnectionRow> = {}) =>
  row({ id, countryCode: "DE", country: "Germany", ...changes });
const panel = () => screen.queryByRole("complementary");
const home = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Home" });

test("starts on the globe, and the list is one click away", async () => {
  live.mockResolvedValue(view([germany("1"), germany("2"), other]));
  await openGlobe();
  expect(screen.getByRole("button", { name: /Germany/ }).textContent).toBe("Germany 2");
  expect(screen.getByRole("button", { name: "1 unknown location" })).toBeTruthy();
  click("Live");
  expect(apps()).toHaveLength(3);
});

test("a line opens the same details as the list", async () => {
  live.mockResolvedValue(view([germany("1"), germany("2", { title: "kite.exe" })]));
  await openGlobe();
  click(/Germany/);
  expect(panel()?.textContent).toContain("2 open connections");
  click(/kite.exe/);
  const fromGlobe = panel()?.textContent;
  // The details stay open on the way to the list.
  click("Live");
  expect(panel()?.textContent).toBe(fromGlobe);
  click("Close");
  click("kite.exe");
  expect(panel()?.textContent).toBe(fromGlobe);
});

test("a line with one connection goes straight to its details", async () => {
  live.mockResolvedValueOnce(view([germany("1")])).mockResolvedValue(view([]));
  await openGlobe();
  click(/Germany/);
  expect(panel()?.textContent).toContain("StateConnected");
  await wait(1000);
  expect(panel()?.textContent).toContain("StateClosed");
  click("Close");
  expect(panel()?.textContent).toContain("No open connections any more.");
});

test("a closed line stays for a moment, then goes", async () => {
  live.mockResolvedValueOnce(view([germany("1")])).mockResolvedValue(view([]));
  await openGlobe();
  await wait(1000);
  expect(screen.getByRole("button", { name: /Germany/ }).textContent).toBe("Germany closed");
  await wait(LINE_STAYS_MS + 3000);
  expect(screen.queryByRole("button", { name: /Germany/ })).toBeNull();
});

test("shows the connections of one line in the list", async () => {
  live.mockResolvedValue(view([germany("1"), germany("2"), other, row({ id: "3", homeNetwork: true, countryCode: null, country: null })]));
  await openGlobe();
  click(/Germany/);
  click("Show in the list");
  expect(apps()).toHaveLength(2);
  click("Globe");
  click("1 on your network");
  click("Close");
  click("Show in the list");
  expect(apps()).toHaveLength(1);
});

test("shows exactly the unknown locations in the list", async () => {
  const noCountry = { countryCode: null, country: null };
  const rows = [row({ id: "1", ...noCountry }), row({ id: "2", ...noCountry }), germany("3", { title: "unknown.exe" })];
  live.mockResolvedValue(view(rows));
  await openGlobe();
  click("2 unknown location");
  click("Show in the list");
  expect(apps()).toEqual(["demo.exe", "demo.exe"]);
});

test("asks for a home, and remembers it", async () => {
  await openGlobe();
  expect(screen.getByText(/Choose your home country/)).toBeTruthy();
  fireEvent.change(home(), { target: { value: "NZ" } });
  await wait(0);
  expect(screen.queryByText(/Choose your home country/)).toBeNull();
  expect(saveSettings).toHaveBeenLastCalledWith({ home: "NZ", flatMap: false, reduceMotion: null });
  fireEvent.click(screen.getByLabelText("Flat map"));
  expect(saveSettings).toHaveBeenLastCalledWith({ home: "NZ", flatMap: true, reduceMotion: null });
});

test("nothing can be chosen, or overwritten, before the saved choices are here", async () => {
  settings.mockReturnValue(new Promise(() => undefined));
  await openGlobe();
  for (const name of ["Flat map", "Reduce motion"]) {
    expect(screen.getByLabelText<HTMLInputElement>(name).disabled).toBe(true);
  }
  expect(home().disabled).toBe(true);
});

test("the globe works even when choices can't be saved", async () => {
  settings.mockRejectedValue("no database");
  saveSettings.mockRejectedValue("no database");
  await openGlobe();
  fireEvent.change(home(), { target: { value: "NZ" } });
  await wait(0);
  expect(home().value).toBe("NZ");
  expect(screen.getByRole("alert").textContent).toContain("won't be remembered: no database");
});

test("demo mode never shows, asks for or deletes real data", async () => {
  live.mockResolvedValue(view([row({ title: "secret.exe" }), germany("2", { title: "secret.exe" })]));
  settings.mockResolvedValue({ home: "NZ", flatMap: false, reduceMotion: null });
  await openGlobe();
  click("Demo");
  await wait(0);
  vi.mocked(invoke).mockClear();
  expect(home().value).toBe("PT");
  expect(screen.getByText("Demo: made-up connections")).toBeTruthy();
  for (const tab of ["Live", "History", "UDP", "Globe"]) {
    click(tab);
    await wait(1500);
    expect(document.body.textContent).not.toContain("secret.exe");
    expect(screen.getByText("Demo")).toBeTruthy();
  }
  fireEvent.change(home(), { target: { value: "FR" } });
  click("History");
  await wait(200);
  click(/Delete everything/);
  click("Yes, delete");
  await wait(1500);
  expect(vi.mocked(invoke)).not.toHaveBeenCalled();

  click("Leave demo");
  await wait(0);
  expect(home().value).toBe("NZ");
  expect(screen.queryByText("Demo: made-up connections")).toBeNull();
  click("Live");
  expect(apps()).toEqual(["secret.exe", "secret.exe"]);
});

test("deleting everything also forgets the home", async () => {
  settings.mockResolvedValue({ home: "NZ", flatMap: true, reduceMotion: true });
  await openHistory();
  click(/Delete everything/);
  click("Yes, delete");
  await wait(200);
  click("Globe");
  expect(home().value).toBe("");
});

test("shows who is connected to where", async () => {
  await open();
  const [headings, line] = screen.getAllByRole("row");
  expect(within(headings).getAllByRole("columnheader").map((heading) => heading.textContent)).toEqual([
    "App",
    "Process ID",
    "IP address",
    "Port",
    "Country",
    "Network owner",
    "State",
  ]);
  expect(cells(line)).toEqual([
    "demo.exe",
    "42",
    "203.0.113.5",
    "443",
    "Exampleland",
    "Example Networks",
    "Connected",
  ]);
});

test("adds new connections and removes closed ones", async () => {
  live.mockResolvedValueOnce(view([row()])).mockResolvedValue(view([other]));
  await open();
  await wait(1000);
  expect(apps()).toEqual(["other.exe"]);
});

test("counts each app once", async () => {
  live.mockResolvedValue(view([row(), row({ id: "3" }), other]));
  await open();
  expect(screen.getByText("2 apps online, 3 connections")).toBeTruthy();
});

const country = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Country" });
const choose = (value: string) => fireEvent.change(country(), { target: { value } });
const elsewhere = row({ id: "4", title: "far.exe", country: "Otherland", countryCode: "XO" });
const atHome = row({ id: "5", title: "home.exe", homeNetwork: true, country: null, countryCode: null });

test("shows only the chosen country", async () => {
  live.mockResolvedValue(view([elsewhere, row(), other, atHome]));
  await open();
  // Each country once, in order. The home network isn't a country.
  expect([...country().options].map((option) => option.text)).toEqual(["All countries", "Exampleland", "Otherland"]);
  choose("Otherland");
  expect(apps()).toEqual(["far.exe"]);
  choose("");
  expect(apps()).toHaveLength(4);
});

test("the chosen country works together with the search", async () => {
  live.mockResolvedValue(view([row(), other, elsewhere]));
  await open();
  choose("Exampleland");
  type("other");
  expect(apps()).toEqual(["other.exe"]);
});

test("keeps the chosen country after its last connection closes", async () => {
  live.mockResolvedValueOnce(view([row(), elsewhere])).mockResolvedValue(view([row()]));
  await open();
  choose("Otherland");
  await wait(1000);
  expect(country().value).toBe("Otherland");
  expect(screen.getByText("No open connection matches.")).toBeTruthy();
});

test("offers the country filter only for live connections", async () => {
  await openHistory();
  expect(screen.queryByRole("combobox")).toBeNull();
});

test("shows a hostile name as plain text", async () => {
  const name = '<img src=x onerror="alert(1)">.exe';
  live.mockResolvedValue(view([row({ title: name, owner: name, services: [name], scriptPath: name })]));
  await open();
  click(name);
  expect(screen.getAllByText(name).length).toBeGreaterThan(1);
  expect(document.querySelector("img")).toBeNull();
});

test("says so when the first look hasn't finished", async () => {
  live.mockResolvedValue(null);
  await open();
  expect(screen.getByText("Reading connections…")).toBeTruthy();
});

test("explains an empty list", async () => {
  live.mockResolvedValue(view([]));
  await open();
  expect(screen.getByText(/No app has an open TCP connection/)).toBeTruthy();
});

test("a failure replaces old rows, then recovers", async () => {
  live.mockResolvedValueOnce(view([row()])).mockRejectedValueOnce("error 5").mockResolvedValue(view([row()]));
  await open();
  await wait(1000);
  expect(screen.getByRole("alert").textContent).toContain("error 5");
  expect(screen.queryByText("demo.exe")).toBeNull();
  await wait(1000);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(apps()).toEqual(["demo.exe"]);
});

test("never asks again while still waiting for an answer", async () => {
  live.mockReturnValue(new Promise(() => {}));
  await open();
  await wait(10_000);
  expect(live).toHaveBeenCalledTimes(1);
});

test("stops asking after the window closes", async () => {
  await open();
  cleanup();
  await wait(5000);
  expect(live).toHaveBeenCalledTimes(1);
});

test("searches every detail", async () => {
  live.mockResolvedValue(view([row({ owner: "Special Networks" }), other]));
  await open();
  type(" SPECIAL ");
  expect(apps()).toEqual(["demo.exe"]);
  type("nothing like this");
  expect(screen.getByText("No open connection matches.")).toBeTruthy();
});

test("sorts by a column, and the other way on a second click", async () => {
  live.mockResolvedValue(view([row({ remotePort: 443 }), other]));
  await open();
  click("Port");
  expect(apps()).toEqual(["other.exe", "demo.exe"]); // 80 comes before 443.
  click("Port");
  expect(apps()).toEqual(["demo.exe", "other.exe"]);
  expect(screen.getByRole("columnheader", { name: "Port" }).getAttribute("aria-sort")).toBe("descending");
});

test("groups connections by app, and opens a group", async () => {
  live.mockResolvedValue(view([row(), row({ id: "3" }), other]));
  await open();
  fireEvent.click(screen.getByLabelText("Group by app"));
  expect(apps()).toEqual(["demo.exe 2 connections", "other.exe 1 connection"]);
  click("demo.exe");
  expect(apps()).toEqual(["demo.exe 2 connections", "demo.exe", "demo.exe", "other.exe 1 connection"]);
});

test("keeps two programs with the same name apart", async () => {
  live.mockResolvedValue(view([row(), row({ id: "3", appPath: "C:\\Fake\\demo.exe" })]));
  await open();
  expect(screen.getByText("2 apps online, 2 connections")).toBeTruthy();
});

test("hides the home network when asked", async () => {
  live.mockResolvedValue(view([row(), { ...other, homeNetwork: true, country: null, owner: null }]));
  await open();
  expect(screen.getByText("Your network")).toBeTruthy();
  fireEvent.click(screen.getByLabelText("Hide my own network"));
  expect(apps()).toEqual(["demo.exe"]);
});

test("explains what it doesn't know", async () => {
  live.mockResolvedValue(view([row({ appPath: null, scriptStatus: "notIdentified", country: null, owner: null })]));
  await open();
  click("demo.exe");
  const details = screen.getByRole("complementary").textContent;
  expect(details).toContain("Windows shows the full path only to admins");
  expect(details).toContain("Not identified");
  expect(details).toContain("Seeing website names needs admin rights");
});

test("details follow a connection until it closes", async () => {
  live.mockResolvedValueOnce(view([row()]));
  live.mockResolvedValueOnce(view([row({ state: "closeWait" })])).mockResolvedValue(view([]));
  await open();
  click("demo.exe");
  const details = () => screen.getByRole("complementary").textContent;
  expect(details()).toContain("StateConnected");
  expect(details()).toContain("Exampleland (approximate)");
  await wait(1000);
  expect(details()).toContain("StateClosing");
  await wait(1000);
  expect(details()).toContain("StateClosed");
  click("Close");
  expect(screen.queryByRole("complementary")).toBeNull();
});

test("a closed connection keeps the latest details", async () => {
  live.mockResolvedValueOnce(view([row({ scriptStatus: "needsAdmin" })]));
  live.mockResolvedValueOnce(view([row({ title: "node: late.js", scriptStatus: "identified", scriptPath: "C:\\late.js" })]));
  // Windows can list a closing connection for a moment after its process has ended.
  live.mockResolvedValueOnce(view([row({ title: "Process has ended", appName: null, state: "closing" })]));
  live.mockResolvedValue(view([]));
  await open();
  click("demo.exe");
  const details = () => screen.getByRole("complementary").textContent;
  await wait(1000);
  expect(details()).toContain("C:\\late.js");
  await wait(1000);
  expect(details()).toContain("C:\\late.js");
  expect(details()).toContain("StateClosing");
  await wait(1000);
  expect(details()).toContain("C:\\late.js");
  expect(details()).toContain("StateClosed");
});

test("warns when history isn't saved or location files are missing", async () => {
  live.mockResolvedValue(view([row()], { historyProblem: "disk full", hasLocations: false }));
  await open();
  expect(screen.getByRole("alert").textContent).toContain("History isn't being saved: disk full");
  expect(screen.getByText(/location files weren't found/)).toBeTruthy();
});

test("lists UDP apps and says that their destination isn't visible", async () => {
  const listener = { id: "u", title: "udp.exe", appPath: null, pid: 9, port: 5353 };
  live.mockResolvedValue(view([], { listeners: [listener] }));
  await open();
  click("UDP");
  expect(cells(screen.getAllByRole("row")[1])).toEqual(["udp.exe", "9", "5353"]);
  expect(screen.getByText(/the destination isn't\s+visible/)).toBeTruthy();
});

test("shows earlier connections in the history", async () => {
  const started = Date.UTC(2026, 0, 2);
  history.mockResolvedValue({ rows: [row({ state: null, started, ended: started + 1000 })], more: true });
  await openHistory();
  expect(apps()).toEqual(["demo.exe"]);
  expect(screen.getByText(/Only the newest matches/)).toBeTruthy();
  click("demo.exe");
  expect(screen.getByRole("complementary").textContent).toContain("2026");
});

test("searches the history once typing stops, and ignores late answers", async () => {
  await openHistory();
  let answerOld: (page: HistoryPage) => void = () => {};
  history.mockReturnValueOnce(new Promise((resolve) => (answerOld = resolve)));
  type("old");
  await wait(200);
  history.mockResolvedValue({ rows: [other], more: false });
  type("n");
  type("new");
  await wait(200);
  answerOld({ rows: [row()], more: false });
  await wait(0);
  expect(history.mock.calls.map(([text]) => text)).toEqual(["", "old", "new"]);
  expect(apps()).toEqual(["other.exe"]);
});

test("asks the history itself to hide the home network", async () => {
  await openHistory();
  fireEvent.click(screen.getByLabelText("Hide my own network"));
  await wait(200);
  expect(history.mock.calls).toEqual([
    ["", false],
    ["", true],
  ]);
});

test("deleted rows disappear at once", async () => {
  history.mockResolvedValueOnce({ rows: [row({ state: null })], more: false });
  await openHistory();
  click(/Delete everything/);
  click("Yes, delete");
  await wait(0);
  expect(screen.queryByText("demo.exe")).toBeNull();
});

test("deletes everything only after a second click", async () => {
  await openHistory();
  click(/Delete everything/);
  expect(deleteEverything).not.toHaveBeenCalled();
  click("Cancel");
  click(/Delete everything/);
  click("Yes, delete");
  await wait(0); // Deleting finishes first.
  await wait(200);
  expect(deleteEverything).toHaveBeenCalledTimes(1);
  expect(history).toHaveBeenCalledTimes(2); // The list is read again.
});

test("says so when deleting fails", async () => {
  deleteEverything.mockRejectedValue("disk error");
  await openHistory();
  click(/Delete everything/);
  click("Yes, delete");
  await wait(0);
  expect(screen.getByRole("alert").textContent).toContain("disk error");
});

const scriptAlert: Alerts["alerts"][number] = {
  id: 7,
  kind: "newScript",
  title: "node.exe ran a new script: a.js",
  text: "Mukhbir hasn't seen this script online before.",
  appId: 3,
  path: "C:\\Demo\\a.js",
  muted: false,
  created: 1_800_000_000_000,
};
const knownApp: Alerts["known"][number] = {
  id: 3,
  name: "node.exe",
  path: "C:\\Demo\\node.exe",
  signature: "signed",
  publisher: "Example Foundation",
  checkFailed: false,
  scripts: ["old.js (C:\\Demo\\old.js)"],
  muted: false,
  baseline: true,
  firstSeen: 1_800_000_000_000,
};

async function openAlerts() {
  await openGlobe();
  click(/^Alerts/);
  await wait(0);
}

test("shows the number of alerts, and lets you dismiss and mute", async () => {
  live.mockResolvedValue(view([], { alertCount: 1 }));
  alerts.mockResolvedValue({ alerts: [scriptAlert], known: [knownApp] });
  await openAlerts();
  expect(screen.getByRole("button", { name: /^Alerts/ }).textContent).toBe("Alerts1");
  expect(screen.getByRole("heading", { name: scriptAlert.title })).toBeTruthy();
  expect(screen.getByText("Example Foundation")).toBeTruthy();
  expect(screen.getByText("From the start")).toBeTruthy();

  click("Mute scripts from this program");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("mute_app", { appId: 3, muted: true });
  click("Dismiss");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("dismiss_alerts", { id: 7 });
  click("Dismiss all");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("dismiss_alerts", { id: null });
});

test("a new alert appears while the page is open", async () => {
  await openAlerts();
  expect(screen.getByText(/^Nothing new/)).toBeTruthy();
  live.mockResolvedValue(view([], { alertCount: 1 }));
  alerts.mockResolvedValue({ alerts: [scriptAlert], known: [] });
  await wait(1000);
  expect(screen.getByRole("heading", { name: scriptAlert.title })).toBeTruthy();
});

test("an alert is corrected when its publisher becomes known", async () => {
  live.mockImplementation(() => Promise.resolve(view([], { alertCount: 1 })));
  alerts.mockResolvedValue({ alerts: [{ ...scriptAlert, text: "Its signature couldn't be checked." }], known: [] });
  await openAlerts();
  alerts.mockResolvedValue({ alerts: [{ ...scriptAlert, text: "The publisher is Demo Ltd." }], known: [] });
  await wait(1000);
  expect(screen.getByText("The publisher is Demo Ltd.")).toBeTruthy();
});

test("clicking a notification opens the alerts, but only once", async () => {
  await openGlobe();
  live.mockResolvedValue(view([], { alertsWanted: 1 }));
  await wait(1000);
  expect(screen.getByText(/^Nothing new/)).toBeTruthy();
  click("Live");
  await wait(1000);
  expect(screen.queryByText(/^Nothing new/)).toBeNull();
});

test("says when a signature couldn't be checked", async () => {
  const unread = { ...knownApp, signature: "notChecked", publisher: null, checkFailed: true } as const;
  alerts.mockResolvedValue({ alerts: [], known: [unread, { ...knownApp, id: 4, checkFailed: true }] });
  await openAlerts();
  expect(screen.getByText("Couldn't check")).toBeTruthy();
  expect(screen.getByText("Example Foundation (couldn't check again)")).toBeTruthy();
});

test("a failed dismissal is reported", async () => {
  alerts.mockResolvedValue({ alerts: [scriptAlert], known: [] });
  sent.mockImplementation((command) =>
    command === "dismiss_alerts" ? Promise.reject(new Error("disk full")) : Promise.resolve(null),
  );
  await openAlerts();
  click("Dismiss");
  await wait(0);
  expect(screen.getByRole("alert").textContent).toContain("disk full");
  await wait(3000); // The page reads the alerts again, which works.
  expect(screen.getByRole("alert").textContent).toContain("disk full");
});

test("offers to start with Windows only when installed", async () => {
  await openAlerts();
  expect(screen.queryByRole("checkbox")).toBeNull();
  cleanup();
  sent.mockImplementation((command) => Promise.resolve(command === "start_with_windows" ? false : null));
  await openAlerts();
  const box = screen.getByRole<HTMLInputElement>("checkbox", { name: "Start with Windows" });
  expect(box.checked).toBe(false);
  fireEvent.click(box);
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("set_start_with_windows", { on: true });
  expect(box.checked).toBe(true);
});

const rule: FirewallRule = {
  name: "Mukhbir 0a",
  group: "Mukhbir",
  description: "",
  program: "C:\\Demo\\<b>demo</b>.exe",
  direction: "Outgoing",
  action: "Block",
  profiles: "All networks",
  protocol: "Any",
  enabled: true,
  limits: "",
};
const preview: BlockPreview = { id: "0a", app: "demo.exe", rule, warnings: ["This blocks all of them."], canChange: true };
const blockedApp: BlockedApp = {
  id: "0a",
  app: "demo.exe",
  rule,
  since: 1_800_000_000_000,
  failed: null,
  status: "Blocked.",
  isProblem: false,
};

/** Opens the details of the first live connection and asks to block its app. */
async function askToBlock() {
  await open();
  fireEvent.click(screen.getAllByRole("row")[1].querySelector("button")!);
  click("Block this app…");
  await wait(0);
}

test("shows the exact rule before blocking, and blocks only after a yes", async () => {
  sent.mockResolvedValue(preview);
  await askToBlock();
  expect(sent.mock.calls).toEqual([["preview_block", { rowId: row().id }]]);
  const text = screen.getByRole("region", { name: "Block demo.exe" }).textContent;
  for (const part of [rule.name, rule.program, "Outgoing", "All networks", "This blocks all of them."]) {
    expect(text).toContain(part);
  }
  click("Block");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("block_app", { id: "0a" });
  blocked = [blockedApp];
  type("203.0.113.5");
  click("See blocked apps");
  await wait(0);
  expect(screen.getByRole("heading", { name: "demo.exe" })).toBeTruthy();
});

test("saying no to Windows is explained, and can be tried again", async () => {
  sent.mockResolvedValueOnce(preview).mockRejectedValueOnce("you said no, so nothing changed");
  await askToBlock();
  click("Block");
  await wait(0);
  expect(screen.getByRole("alert").textContent).toBe("Not blocked: you said no, so nothing changed.");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Block" }).disabled).toBe(false);
});

test("a program that can't be blocked says why", async () => {
  sent.mockRejectedValue("Windows needs this program, so Mukhbir won't block it");
  await askToBlock();
  expect(screen.getByRole("alert").textContent).toContain("Windows needs this program");
});

test("a copy that isn't installed shows the rule but can't block", async () => {
  sent.mockResolvedValue({ ...preview, canChange: false });
  await askToBlock();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Block" }).disabled).toBe(true);
  expect(panel()?.textContent).toContain("installed in Program Files");
});

test("there is nothing to block when the path is hidden", async () => {
  live.mockResolvedValue(view([row({ appPath: null })]));
  await open();
  fireEvent.click(screen.getAllByRole("row")[1].querySelector("button")!);
  expect(screen.queryByRole("button", { name: "Block this app…" })).toBeNull();
});

test("undo asks for one rule and then reads the list again", async () => {
  blocked = [blockedApp];
  await open();
  click("Blocked");
  await wait(0);
  blocked = [];
  click("Undo the block of demo.exe");
  await wait(0);
  expect(sent).toHaveBeenCalledWith("unblock_app", { id: "0a" });
  expect(screen.getByText(/isn't blocking anything/)).toBeTruthy();
});

test("a slow answer from before the undo doesn't bring the app back", async () => {
  live.mockImplementation(() => Promise.resolve(view([row()])));
  blocked = [blockedApp];
  await open();
  click("Blocked");
  await wait(0);
  let answer: (old: { apps: BlockedApp[]; canChange: boolean }) => void = () => expect.fail("never asked");
  blockedApps.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)));
  await wait(1000); // The page asks again, and this time the answer is slow.
  blocked = [];
  click("Undo the block of demo.exe");
  await wait(0);
  answer({ apps: [blockedApp], canChange });
  await wait(0);
  expect(screen.queryByRole("heading", { name: "demo.exe" })).toBeNull();
});

test("answers that take longer than a second still arrive", async () => {
  live.mockImplementation(() => Promise.resolve(view([row()])));
  blockedApps.mockImplementation(
    () => new Promise((resolve) => setTimeout(() => resolve({ apps: [blockedApp], canChange }), 1500)),
  );
  await open();
  click("Blocked");
  await wait(1600);
  expect(screen.getByRole("heading", { name: "demo.exe" })).toBeTruthy();
});

test("a block that doesn't work is marked", async () => {
  blocked = [{ ...blockedApp, status: "This block isn't working.", isProblem: true, failed: 1_800_000_060_000 }];
  live.mockResolvedValue(view([row()], { blockProblems: 1 }));
  await open();
  click(/^Blocked/);
  await wait(0);
  const card = screen.getByText("This block isn't working.").closest("li")!;
  expect(card.className).toBe("serious");
  expect(card.textContent).toContain("It went online at");
});

test("after deleting everything, blocked apps are listed with a way to undo them", async () => {
  blocked = [blockedApp];
  await openHistory();
  click("Delete everything…");
  click("Yes, delete");
  await wait(200);
  expect(screen.getByRole("status").textContent).toContain("Still blocked: demo.exe.");
  click("Undo blocks…");
  await wait(0);
  expect(screen.getByRole("button", { name: "Undo the block of demo.exe" })).toBeTruthy();
});

const report = (changes: Partial<Report> = {}): Report => ({
  started: 0,
  stopped: 1000,
  incomplete: [],
  summary: ["2 programs ran, and contacted 1 server."],
  servers: [
    {
      name: "example.com", domain: "example.com", domainSource: "dns", ips: ["192.0.2.1"], ports: [443], owners: ["Example Net"],
      countries: ["Exampleland"], homeNetwork: false, isNew: true, note: null, processes: [1],
    },
  ],
  processes: ["powershell.exe", "node: demo"].map((title, depth) => ({
    parent: depth ? 0 : null, depth, title, path: null, scriptPath: null, started: 0, ended: null, parentDiffers: false,
    servers: depth ? [0] : [], onlyLookedUp: [],
  })),
  unrelated: [{ title: "Browser.exe", path: null, servers: ["news.example"] }],
  ...changes,
});

async function openRecord() {
  await openGlobe();
  click("Install Watch");
  await wait(0);
}

test("records an install and shows its report", async () => {
  sent.mockImplementation((command) => {
    if (command === "start_recording") recording = { ...recording, state: "recording", since: 0 };
    if (command !== "stop_recording") return Promise.resolve(null);
    recording = { ...recording, state: "idle", since: null };
    return Promise.resolve({ id: 7, report: report() });
  });
  await openRecord();
  click("Start recording");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("start_recording", { alsoRow: null });
  click("Stop");
  await wait(0);
  const shown = within(screen.getByRole("article"));
  expect(shown.getByText("example.com").textContent).toContain("New");
  expect(shown.getByText("Contacted by node: demo")).toBeTruthy();
  expect(shown.getByText(/Browser\.exe/)).toBeTruthy();
  expect(shown.queryByText("INCOMPLETE")).toBeNull();
});

test("an incomplete report says so before anything else", async () => {
  saved = [{ id: 3, started: 0, stopped: 1 }];
  sent.mockResolvedValue(report({ incomplete: ["1 event got lost."] }));
  await openRecord();
  fireEvent.click(within(screen.getByRole("main")).getByRole("button", { name: new Date(0).toLocaleString() }));
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("recording", { id: 3 });
  const headings = within(screen.getByRole("article")).getAllByRole("heading");
  expect(headings[0].textContent).toBe("INCOMPLETE");
  expect(screen.getByText("1 event got lost.")).toBeTruthy();
});

test("can also record an app that's already open", async () => {
  live.mockResolvedValue(view([row(), row({ id: "9" }), other]));
  await openRecord();
  const choices = within(screen.getByRole("combobox")).getAllByRole("option");
  expect(choices).toHaveLength(3);
  fireEvent.change(screen.getByRole("combobox"), { target: { value: other.appPath } });
  click("Start recording");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("start_recording", { alsoRow: other.id });
});

test("says why it can't record, and when you said no", async () => {
  recording.problem = "recording works only when Mukhbir is installed in Program Files";
  live.mockImplementation(() => Promise.resolve(view([row()])));
  await openRecord();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Start recording" }).disabled).toBe(true);
  expect(screen.getByText(/installed in Program Files/)).toBeTruthy();
  recording = { ...recording, problem: null };
  await wait(1000);
  sent.mockRejectedValue("you said no, so nothing was recorded");
  click("Start recording");
  await wait(0);
  expect(screen.getByRole("alert").textContent).toContain("you said no");
});

test("a recording that stopped by itself says so", async () => {
  recording = { state: "recording", since: 0, hasEnded: true, problem: null };
  await openRecord();
  expect(screen.getByText(/stopped by itself/)).toBeTruthy();
});

test("shows the exact text before saving it", async () => {
  saved = [{ id: 3, started: 0, stopped: 1 }];
  sent.mockImplementation((command) =>
    Promise.resolve(command === "recording" ? report() : command === "recording_text" ? "the exact text" : "C:\\Demo\\report.txt"),
  );
  await openRecord();
  fireEvent.click(within(screen.getByRole("main")).getByRole("button", { name: new Date(0).toLocaleString() }));
  await wait(0);
  expect(screen.queryByRole("button", { name: "Save in Downloads" })).toBeNull();
  click("Show what would be saved");
  await wait(0);
  expect(screen.getByText("the exact text")).toBeTruthy();
  click("Save in Downloads");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("export_recording", { id: 3 });
  expect(screen.getByText(/Saved as/)).toBeTruthy();
});

test("another report never shows the old one's text", async () => {
  saved = [{ id: 3, started: 0, stopped: 1 }];
  recording = { ...recording, state: "recording", since: 0 };
  sent.mockImplementation((command) => {
    if (command === "recording") return Promise.resolve(report());
    if (command === "recording_text") return Promise.resolve("the old text");
    return Promise.resolve({ id: 4, report: report() });
  });
  await openRecord();
  fireEvent.click(within(screen.getByRole("main")).getByRole("button", { name: new Date(0).toLocaleString() }));
  await wait(0);
  click("Show what would be saved");
  await wait(0);
  expect(screen.getByText("the old text")).toBeTruthy();
  click("Stop");
  await wait(0);
  expect(screen.queryByText("the old text")).toBeNull();
  expect(screen.queryByRole("button", { name: "Save in Downloads" })).toBeNull();
});

test("a slow old answer does not replace a newer one", async () => {
  live.mockImplementation(() => Promise.resolve(view([row()])));
  recording = { ...recording, state: "recording", since: 0 };
  await openRecord();
  let answerLate: ((late: RecordingStatus) => void) | undefined;
  const usual = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command !== "recording_status") return usual(command, args);
    vi.mocked(invoke).mockImplementation(usual);
    return new Promise((resolve) => (answerLate = resolve as (late: RecordingStatus) => void));
  });
  await wait(1000);
  recording = { ...recording, state: "idle", since: null };
  await wait(1000);
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  answerLate!({ ...recording, state: "recording", since: 0 });
  await wait(0);
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
});

test("a recording that couldn't be saved can be saved again", async () => {
  recording = { ...recording, state: "unsaved" };
  sent.mockResolvedValue({ id: 4, report: report() });
  await openRecord();
  click("Try saving again");
  await wait(0);
  expect(sent).toHaveBeenLastCalledWith("stop_recording", undefined);
  expect(screen.getByRole("article")).toBeTruthy();
});

test("a slow status still arrives", async () => {
  const usual = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation((command, args) =>
    command === "recording_status"
      ? new Promise((resolve) => setTimeout(() => resolve(recording), 1500))
      : usual(command, args),
  );
  await openRecord();
  await wait(4000);
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Start recording" }).disabled).toBe(false);
});

test("a status problem goes away when reading works again", async () => {
  await openRecord();
  const usual = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation((command, args) =>
    command === "recording_status" ? Promise.reject(new Error("broken")) : usual(command, args),
  );
  await wait(1000);
  expect(screen.getByRole("alert").textContent).toContain("broken");
  vi.mocked(invoke).mockImplementation(usual);
  await wait(1000);
  expect(screen.queryByRole("alert")).toBeNull();
});

test("shows its version, and where new ones are", async () => {
  await openGlobe();
  expect(screen.getByRole("contentinfo").textContent).toMatch(/Mukhbir \d+\.\d+\.\d+ .*\/releases/);
});
