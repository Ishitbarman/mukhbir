// Runs the real script against a throwaway git repo.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";

const scripts = import.meta.dirname;
// Built from parts, so this file passes the check it is testing.
const realAddress = [8, 8, 4, 4].join(".");
let repo;

// Git sets GIT_* variables inside hooks. They would point these commands at the real repo.
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")));
env.CI = "true";

const git = (...args) => execFileSync("git", ["-c", "core.hooksPath=none", ...args], { cwd: repo, env, stdio: "pipe" });
const check = (script, ...args) => spawnSync(process.execPath, [script, ...args], { cwd: repo, env, encoding: "utf8" });
const save = (name, text) => writeFileSync(path.join(repo, name), text);

function commit(message) {
  git("add", "-A");
  git("commit", "-q", "-m", message);
}

before(() => {
  repo = mkdtempSync(path.join(tmpdir(), "privacy-check-"));
  git("init", "-q", "-b", "main");
  git("config", "user.name", "Example");
  git("config", "user.email", "1+example@users.noreply.github.com");
  save("a.txt", "base\n");
  commit("base");
  git("switch", "-q", "-c", "other");
  save("a.txt", "other\n");
  commit("other");
  git("switch", "-q", "main");
  save("a.txt", "main\n");
  commit("main");
});

after(() => rmSync(repo, { recursive: true, force: true }));

test("passes a clean history", () => {
  const result = check(path.join(scripts, "privacy-check.mjs"), "--history", "HEAD");
  assert.equal(result.status, 0, result.stderr);
});

test("finds a leak that exists only in a merge commit", () => {
  assert.throws(() => git("merge", "-q", "--no-ff", "other"), "the merge should conflict");
  save("a.txt", `resolved ${realAddress}\n`);
  commit("merge");
  assert.equal(git("show", "-s", "--format=%P", "HEAD").toString().trim().split(" ").length, 2, "not a merge commit");
  const result = check(path.join(scripts, "privacy-check.mjs"), "--history", "HEAD");
  assert.equal(result.status, 1);
  assert.ok(!result.stderr.includes(realAddress));
});

test("still checks when it is started through a linked folder", () => {
  const link = path.join(repo, "linked");
  symlinkSync(scripts, link, "junction");
  save("message.txt", realAddress);
  const result = check(path.join(link, "privacy-check.mjs"), "--text", "message.txt");
  rmSync(link);
  assert.equal(result.status, 1);
});
