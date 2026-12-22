import { invoke } from "@tauri-apps/api/core";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import type { ConnectionRow, HistoryPage, LiveView, Settings } from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function row(changes: Partial<ConnectionRow> = {}): ConnectionRow {
  return {
    id: "1",
    title: "demo.exe",
    appName: "demo.exe",
    appPath: "C:\\Demo\\demo.exe",
    pid: 42,
    services: [],
    scriptStatus: "notAHost",
    scriptPath: null,
    scriptPackage: null,
    remoteIp: "203.0.113.5",
    remotePort: 443,
    homeNetwork: false,
    countryCode: "XE",
    country: "Exampleland",
    owner: "Example Networks",
    asn: 65000,
    domain: null,
    domainSource: null,
    state: "established",
    started: null,
    ended: null,
    ...changes,
  };
}

const other = row({ id: "2", title: "other.exe", appName: "other.exe", appPath: "C:\\other.exe", remotePort: 80 });

function view(connections: ConnectionRow[], changes: Partial<LiveView> = {}): LiveView {
  return { connections, listeners: [], hasLocations: true, historyProblem: null, ...changes };
}

// What the Rust side answers. Tests change these.
const live = vi.fn<() => Promise<LiveView | null>>();
const history = vi.fn<(text: string, hideHomeNetwork: boolean) => Promise<HistoryPage>>();
const deleteEverything = vi.fn<() => Promise<null>>();
const settings = vi.fn<() => Promise<Settings>>();
const saveSettings = vi.fn<(settings: Settings) => Promise<null>>();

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
  // The test browser has no canvas and never changes size.
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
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
    throw new Error(`unknown command ${command}`);
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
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
