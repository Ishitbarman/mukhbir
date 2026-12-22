import { invoke } from "@tauri-apps/api/core";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import type { ConnectionRow } from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const answer = vi.mocked(invoke);

function row(changes: Partial<ConnectionRow> = {}): ConnectionRow {
  return {
    id: "1",
    appName: "demo.exe",
    pid: 42,
    remoteIp: "203.0.113.5",
    remotePort: 443,
    state: "established",
    ...changes,
  };
}

/** Lets time pass, and lets React show whatever changed. */
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

async function open() {
  render(<App />);
  await wait(0);
}

beforeEach(() => {
  vi.useFakeTimers();
  answer.mockReset();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

test("shows app name, process ID, IP, port and state", async () => {
  answer.mockResolvedValue([row()]);
  await open();
  const cells = within(screen.getAllByRole("row")[1]).getAllByRole("cell");
  expect(cells.map((cell) => cell.textContent)).toEqual(["demo.exe", "42", "203.0.113.5", "443", "established"]);
  const headings = screen.getAllByRole("columnheader").map((heading) => heading.textContent);
  expect(headings).toEqual(["App", "Process ID", "IP address", "Port", "State"]);
  expect(answer).toHaveBeenCalledWith("list_connections");
});

test("adds new connections and removes closed ones", async () => {
  answer.mockResolvedValueOnce([row()]).mockResolvedValue([row({ id: "2", appName: "other.exe" })]);
  await open();
  await wait(1000);
  expect(screen.queryByText("demo.exe")).toBeNull();
  expect(screen.getByText("other.exe")).toBeTruthy();
});

test("counts each app once", async () => {
  answer.mockResolvedValue([row(), row({ id: "2" }), row({ id: "3", appName: "other.exe" })]);
  await open();
  expect(screen.getByText("2 apps online, 3 connections")).toBeTruthy();
});

test("shows a hostile name as plain text", async () => {
  const name = '<img src=x onerror="alert(1)">.exe';
  answer.mockResolvedValue([row({ appName: name })]);
  await open();
  expect(screen.getByText(name)).toBeTruthy();
  expect(document.querySelector("img")).toBeNull();
});

test("says so when the process has ended", async () => {
  answer.mockResolvedValue([row({ appName: null })]);
  await open();
  expect(screen.getByText("Process has ended")).toBeTruthy();
});

test("explains an empty list", async () => {
  answer.mockResolvedValue([]);
  await open();
  expect(screen.getByText(/No app has an open TCP connection/)).toBeTruthy();
});

test("a failure replaces old rows, then recovers", async () => {
  answer.mockResolvedValueOnce([row()]).mockRejectedValueOnce("error 5").mockResolvedValue([row()]);
  await open();
  await wait(1000);
  expect(screen.getByRole("alert").textContent).toContain("error 5");
  expect(screen.queryByText("demo.exe")).toBeNull();
  await wait(1000);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByText("demo.exe")).toBeTruthy();
});

test("never asks again while still waiting for an answer", async () => {
  answer.mockReturnValue(new Promise(() => {}));
  await open();
  await wait(10_000);
  expect(answer).toHaveBeenCalledTimes(1);
});

test("stops asking after the window closes", async () => {
  answer.mockResolvedValue([]);
  await open();
  cleanup();
  await wait(5000);
  expect(answer).toHaveBeenCalledTimes(1);
});
