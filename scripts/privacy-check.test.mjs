import assert from "node:assert/strict";
import { test } from "node:test";
import { scanFileName, scanText } from "./privacy-check.mjs";

const problems = (text, options) => scanText(text, options).map((item) => item.problem);
// Built from parts, so this file passes the check it is testing.
const realV4 = [8, 8, 4, 4].join(".");
const realV6 = ["2606", "4700", "", "1111"].join(":");

test("allows documentation and loopback addresses", () => {
  const text = "192.0.2.10 198.51.100.7:443 203.0.113.9 2001:db8::5 [::1]:80 127.0.0.1 ::ffff:192.0.2.1";
  assert.deepEqual(problems(text), []);
});

test("catches real IPv4 and IPv6 addresses", () => {
  assert.equal(problems(`remote ${realV4}:443`).length, 1);
  assert.equal(problems(`Address ${realV4}.`).length, 1);
  assert.equal(problems(`remote [${realV6}]:443`).length, 1);
  assert.equal(problems(`::ffff:${realV4}`).length, 1);
});

test("does not mistake code, times or versions for addresses", () => {
  assert.deepEqual(problems("use std::net::IpAddr; at 12:30:45 with version 1.2.3"), []);
});

test("catches private words in any case, but allows the public name", () => {
  const options = { words: ["sam"], allow: ["SamExample"] };
  assert.deepEqual(problems("hello SAM", options), ["private word"]);
  assert.deepEqual(problems("github.com/SamExample/app", options), []);
  assert.deepEqual(problems("SamExample and sam", options), ["private word"]);
});

test("catches home folders with either slash", () => {
  const home = ["C:", "Users", "someone", "code"];
  assert.deepEqual(problems(home.join("\\")), ["home folder path"]);
  assert.deepEqual(problems(home.join("\\\\")), ["home folder path"]);
  assert.deepEqual(problems(home.join("/")), ["home folder path"]);
  assert.deepEqual(problems("C:\\Users\\example\\app.exe"), []);
});

test("never repeats the private text it found", () => {
  assert.ok(!JSON.stringify(scanText(`secret ${realV4}`, { words: ["secret"] })).includes("secret"));
});

test("blocks files that can hold private data", () => {
  assert.ok(scanFileName("history.db"));
  assert.ok(scanFileName("docs/screenshot.png"));
  assert.equal(scanFileName("docs/demo.gif"), null);
  assert.ok(scanFileName("docs/other.gif"));
  assert.ok(scanFileName("ui/docs/demo.gif"));
  assert.equal(scanFileName("src-tauri/icons/icon.png"), null);
  assert.equal(scanFileName("README.md"), null);
});
