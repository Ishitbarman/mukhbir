// Records docs/demo.gif from demo mode, which shows only made-up data. It runs on GitHub's
// throwaway computers, in an ordinary browser, so there is nothing real it could show.
//
//   npm run dev                       in another terminal
//   node scripts/record-demo.mjs      needs Chrome and ffmpeg
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const OUTPUT = path.join(import.meta.dirname, "..", "docs", "demo.gif");
const PORT = 9333;
const SIZE = { width: 1100, height: 680 };

async function until(what, attempt) {
  for (let i = 0; i < 60; i++) {
    const answer = await attempt().catch(() => undefined);
    if (answer) return answer;
    await sleep(250);
  }
  throw new Error(`${what} didn't happen`);
}

const folder = mkdtempSync(path.join(os.tmpdir(), "mukhbir-demo-"));
const browser = spawn(process.env.CHROME ?? "google-chrome", [
  "--headless=new", "--no-sandbox", "--no-first-run", `--remote-debugging-port=${PORT}`,
  `--user-data-dir=${path.join(folder, "profile")}`, `--window-size=${SIZE.width},${SIZE.height}`, "http://localhost:1420",
], { stdio: "ignore" });

try {
  const pages = () => fetch(`http://127.0.0.1:${PORT}/json/list`).then((answer) => answer.json());
  const page = await until("Opening the browser", async () => (await pages()).find(({ type }) => type === "page"));
  const socket = new globalThis.WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => Object.assign(socket, { onopen: resolve, onerror: reject }));
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    const answer = waiting.get(id);
    if (typeof answer === "function") answer(error ? Promise.reject(new Error(error.message)) : result);
    waiting.delete(id);
  };
  let last = 0;
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      waiting.set(++last, resolve);
      socket.send(JSON.stringify({ id: last, method, params }));
    });
  const run = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const press = (name) =>
    until(`Finding "${name}"`, () =>
      run(`(() => {
        const button = [...document.querySelectorAll("button")].find((b) => b.textContent.trim().startsWith(${JSON.stringify(name)}));
        button?.click();
        return !!button;
      })()`),
    );

  const frames = [];
  const film = async (ms) => {
    if (!(await run(`document.querySelector("header .demo") !== null`))) throw new Error("this isn't demo mode");
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const started = Date.now();
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      const file = path.join(folder, `${String(frames.length).padStart(4, "0")}.png`);
      writeFileSync(file, Buffer.from(data, "base64"));
      await sleep(Math.max(0, 125 - (Date.now() - started)));
      frames.push({ file, seconds: (Date.now() - started) / 1000 });
    }
  };

  await send("Emulation.setDeviceMetricsOverride", { ...SIZE, deviceScaleFactor: 1, mobile: false });
  await press("Demo");
  await sleep(1500);
  await film(5000);
  await press("Live");
  await film(2500);
  await press("Alerts");
  await film(2500);
  await press("Install Watch");
  await press("Start recording");
  await film(1500);
  await press("Stop");
  await film(4000);

  const list = path.join(folder, "frames.txt");
  const lines = frames.map(({ file, seconds }) => `file '${file.replaceAll("\\", "/")}'\nduration ${seconds}`);
  writeFileSync(list, lines.join("\n"));
  const look = "fps=8,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=96[p];[b][p]paletteuse=dither=none:diff_mode=rectangle";
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list, "-vf", look, OUTPUT], { stdio: "inherit" });
  console.log(`Recorded ${frames.length} pictures in docs/demo.gif.`);
} finally {
  browser.kill();
}
