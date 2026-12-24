import { expect, test } from "vitest";
import { createDemo } from "./demo";
import { overview } from "./globe/destinations";

const START = 1_800_000_000_000;

function demoAt() {
  let now = START;
  const demo = createDemo(() => now);
  return { demo, wait: (seconds: number) => (now += seconds * 1000) };
}

test("uses only addresses that are reserved for documentation", async () => {
  const { rows } = await demoAt().demo.history("", false);
  expect(rows.length).toBeGreaterThan(20);
  for (const { remoteIp, appPath } of rows) {
    expect(remoteIp).toMatch(/^(192\.0\.2|198\.51\.100|203\.0\.113)\.\d{1,3}$/);
    expect(appPath).toMatch(/^C:\\Demo\\/);
  }
});

test("has something to show for every part of the globe", async () => {
  const { demo, wait } = demoAt();
  const seen = new Set<number>();
  for (let second = 0; second < 30; second++) {
    const view = await demo.live();
    const { destinations, unknown } = overview(view?.connections ?? []);
    expect(destinations.length).toBeGreaterThan(6);
    expect(unknown.length).toBeGreaterThan(0);
    seen.add(view?.connections.length ?? 0);
    wait(1);
  }
  expect(seen.size).toBeGreaterThan(2); // Connections come and go.
});

test("the live list and the history agree", async () => {
  const { demo, wait } = demoAt();
  wait(37);
  const live = (await demo.live())?.connections.map(({ id }) => id).sort();
  const { rows } = await demo.history("", false);
  expect(rows.filter(({ ended }) => ended === null).map(({ id }) => id).sort()).toEqual(live);
  expect(new Set(rows.map(({ id }) => id)).size).toBe(rows.length);
});

test("deleting leaves only what is open", async () => {
  const { demo } = demoAt();
  await demo.deleteEverything();
  const { rows } = await demo.history("", false);
  expect(rows.every(({ ended }) => ended === null)).toBe(true);
});

test("alerts are made up, and dismissing works", async () => {
  const { demo } = demoAt();
  const { alerts, known } = await demo.alerts();
  expect((await demo.live())?.alertCount).toBe(alerts.length);
  for (const { path } of [...alerts, ...known]) expect(path).toMatch(/^C:\\Demo\\/);
  await demo.dismissAlerts(alerts[0].id);
  expect((await demo.alerts()).alerts).toEqual(alerts.slice(1));
  await demo.dismissAlerts(null);
  expect((await demo.live())?.alertCount).toBe(0);
  expect(await demo.startWithWindows()).toBeNull();
});

test("blocking is made up too, and can be undone", async () => {
  const { demo } = demoAt();
  const row = (await demo.live())!.connections[0];
  const count = async () => (await demo.blockedApps()).apps.length;
  const before = await count();
  const { id, rule } = await demo.previewBlock(row.id);
  expect(rule.program).toMatch(/^C:\\Demo\\/);
  expect(await count()).toBe(before);
  await demo.blockApp(id);
  expect(await count()).toBe(before + 1);
  expect((await demo.live())!.connections.some(({ appPath }) => appPath === row.appPath)).toBe(false);
  await expect(demo.previewBlock(row.id)).rejects.toThrow("already blocked");
  await demo.unblockApp(id);
  expect(await count()).toBe(before);
});

test("after deleting, what is online counts as known without an alert", async () => {
  const { demo } = demoAt();
  await demo.deleteEverything();
  const { alerts, known } = await demo.alerts();
  expect(alerts).toEqual([]);
  expect(known.length).toBeGreaterThan(0);
  expect(known.every(({ baseline }) => baseline)).toBe(true);
});

test("a demo recording is made up, and is deleted with everything else", async () => {
  const { demo, wait } = demoAt();
  await demo.startRecording(null);
  expect((await demo.recordingStatus()).state).toBe("recording");
  wait(20);
  const { id, report } = await demo.stopRecording();
  for (const { name, ips } of report.servers) {
    expect(name).toMatch(/\.example$/);
    for (const ip of ips) expect(ip).toMatch(/^(192\.0\.2|198\.51\.100|203\.0\.113)\./);
  }
  expect(await demo.recording(id)).toEqual(report);
  await expect(demo.exportRecording(id)).rejects.toThrow("no files");
  await demo.deleteEverything();
  expect(await demo.recordings()).toEqual([]);
  await expect(demo.recordingText(id)).rejects.toThrow("gone");
});
